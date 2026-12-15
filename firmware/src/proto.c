/*
 * SPDX-License-Identifier: Apache-2.0
 */

#include "proto.h"

#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include <zephyr/device.h>
#include <zephyr/drivers/uart.h>
#include <zephyr/kernel.h>
#include <zephyr/drivers/hwinfo.h>
#include <zephyr/sys/reboot.h>
#include <zephyr/bluetooth/bluetooth.h>

#include <nrf.h>
#include <zephyr/sys/ring_buffer.h>

#include "actions.h"
#include "ble.h"
#include "cfg.h"
#include "hid.h"
#include "macro.h"
#include "hosts.h"
#include "panel.h"
#include "store.h"
#include "usb.h"

#define RX_RING_SIZE 8192
#define LINE_MAX    4096
#define REPLY_MAX   4096

RING_BUF_DECLARE(rx_ring, RX_RING_SIZE);

static const struct device *cdc;
static bool dtr;
static int hid_err;
static int ble_err;

void proto_set_dtr(bool on)
{
	dtr = on;
}

void proto_set_hid_status(int err)
{
	hid_err = err;
}

void proto_set_ble_status(int err)
{
	ble_err = err;
}

static void cdc_irq(const struct device *dev, void *user_data)
{
	uint8_t buf[64];
	int len;

	ARG_UNUSED(user_data);

	while (uart_irq_update(dev) && uart_irq_is_pending(dev)) {
		if (!uart_irq_rx_ready(dev)) {
			continue;
		}

		len = uart_fifo_read(dev, buf, sizeof(buf));
		if (len > 0) {
			(void)ring_buf_put(&rx_ring, buf, len);
		}
	}
}

/*
 * uart_tx() ends up in cdc_acm_fifo_fill(), which only accepts calls from the
 * driver work queue and silently drops data from other contexts. uart_poll_out()
 * is context independent.
 */
struct event_msg {
	char line[128];
};

K_MSGQ_DEFINE(event_q, sizeof(struct event_msg), 8, 4);

static void send_line(const char *line)
{
	const char *p;

	if (cdc == NULL) {
		return;
	}

	for (p = line; *p != '\0'; p++) {
		uart_poll_out(cdc, (unsigned char)*p);
	}
	uart_poll_out(cdc, (unsigned char)'\n');
}

static void send_info(void)
{
	char out[320];
	uint32_t reset_cause = 0U;

	(void)hwinfo_get_reset_cause(&reset_cause);

	snprintf(out, sizeof(out),
		 "{\"ok\":true,\"proto\":1,\"fw\":\"0.3.35\","
		 "\"hw\":\"promicro_nrf52840\",\"hid\":%d,\"hid_err\":%d,"
		 "\"ready\":%d,\"ble\":%d,\"ble_err\":%d,\"conn\":%d,"
		 "\"tx\":%d,\"adv_err\":%d,\"slot\":%u,"
		 "\"btn\":%d,\"pairing\":%d,\"sec\":%d,"
		 "\"up\":%u,\"reset\":%u,"
		 "\"caps\":[\"hid\",\"usb\",\"ble\",\"cdc\",\"cfg\"]}",
		 hid_err == 0 ? 1 : 0, hid_err, hid_ready() ? 1 : 0,
		 ble_err == 0 ? 1 : 0, ble_err, ble_connected() ? 1 : 0,
		 hid_get_transport(), ble_adv_error(), g_cfg.active_slot,
		 panel_button_pressed() ? 1 : 0, hosts_pairing_active() ? 1 : 0,
		 ble_last_security_error(), (unsigned int)(k_uptime_get() / 1000),
		 (unsigned int)reset_cause);
	send_line(out);
}

static void send_cfg(void)
{
	char body[REPLY_MAX - 192];
	char out[REPLY_MAX];

	if (cfg_to_json(&g_cfg, body, sizeof(body)) < 0) {
		send_line("{\"ok\":false,\"err\":\"cfg_too_big\"}");
		return;
	}

	snprintf(out, sizeof(out), "{\"ok\":true,\"crc\":\"%08x\",\"cfg\":%s}",
		 (unsigned int)cfg_crc(&g_cfg), body);
	send_line(out);
}

static void send_err(const char *code)
{
	char out[96];

	snprintf(out, sizeof(out), "{\"ok\":false,\"err\":\"%s\"}", code);
	send_line(out);
}

static int parse_slot(const char *line)
{
	const char *p = strstr(line, "\"slot\"");

	if (p == NULL) {
		return -1;
	}

	p = strchr(p, ':');
	if (p == NULL) {
		return -1;
	}

	return atoi(p + 1);
}

static void handle_line(char *line)
{
	if (line[0] != '{') {
		return; /* diagnostic output, not a command */
	}

	dtr = true;

	if (strstr(line, "\"hello\"") != NULL || strstr(line, "\"info\"") != NULL) {
		send_info();
		return;
	}

	if (strstr(line, "\"ping\"") != NULL) {
		char out[64];

		snprintf(out, sizeof(out), "{\"ok\":true,\"t\":%u}",
			 (unsigned int)k_uptime_get_32());
		send_line(out);
		return;
	}

	if (strstr(line, "\"get_cfg\"") != NULL) {
		send_cfg();
		return;
	}

	if (strstr(line, "\"reset_cfg\"") != NULL) {
		cfg_defaults(&g_cfg);
		if (store_save(&g_cfg) != 0) {
			send_err("flash");
			return;
		}
		send_cfg();
		return;
	}

	if (strstr(line, "\"new_id\"") != NULL) {
		int rc = ble_new_identity();
		char out[80];

		snprintf(out, sizeof(out), "{\"ok\":true,\"del\":%d}", rc);
		send_line(out);
		k_msleep(80);
		sys_reboot(SYS_REBOOT_COLD);
		return;
	}

	if (strstr(line, "\"dfu\"") != NULL) {
		send_line("{\"ok\":true}");
		k_msleep(50);
		NRF_POWER->GPREGRET = 0x57U;
		sys_reboot(SYS_REBOOT_COLD);
		return;
	}

	if (strstr(line, "\"reboot\"") != NULL) {
		send_line("{\"ok\":true}");
		k_msleep(50);
		sys_reboot(SYS_REBOOT_COLD);
		return;
	}

	if (strstr(line, "\"select_slot\"") != NULL ||
	    strstr(line, "\"pair_slot\"") != NULL ||
	    strstr(line, "\"unpair_slot\"") != NULL) {
		char out[96];
		int slot = parse_slot(line);

		if (slot < 0 || slot >= PTT_HOST_COUNT) {
			send_err("slot");
			return;
		}

		if (strstr(line, "\"pair_slot\"") != NULL) {
			hosts_pair((uint8_t)slot);
		} else if (strstr(line, "\"unpair_slot\"") != NULL) {
			hosts_clear((uint8_t)slot);
		} else {
			hosts_select((uint8_t)slot);
		}

		snprintf(out, sizeof(out), "{\"ok\":true,\"slot\":%d}", slot);
		send_line(out);
		return;
	}

	if (strstr(line, "\"unpair_all\"") != NULL) {
		(void)bt_unpair(BT_ID_DEFAULT, NULL);
		send_line("{\"ok\":true}");
		return;
	}

	if (strstr(line, "\"hosts\"") != NULL) {
		char out[256];
		int n = 0;

		n += snprintf(out + n, sizeof(out) - (size_t)n,
			      "{\"ok\":true,\"active\":%u,\"conn\":[%d,%d,%d],"
			      "\"peers\":[",
			      hosts_active(),
			      ble_slot_connected(0) ? 1 : 0,
			      ble_slot_connected(1) ? 1 : 0,
			      ble_slot_connected(2) ? 1 : 0);
		for (int i = 0; i < PTT_HOST_COUNT; i++) {
			bt_addr_le_t a;
			char text[BT_ADDR_LE_STR_LEN] = "";

			if (hosts_peer((uint8_t)i, &a)) {
				bt_addr_le_to_str(&a, text, sizeof(text));
			}
			n += snprintf(out + n, sizeof(out) - (size_t)n, "%s\"%s\"",
				      i == 0 ? "" : ",", text);
		}
		snprintf(out + n, sizeof(out) - (size_t)n, "]}");
		send_line(out);
		return;
	}

	if (strstr(line, "\"adv\"") != NULL) {
		char out[96];
		int stopped = bt_le_adv_stop();
		int started = ble_adv_start();

		snprintf(out, sizeof(out),
			 "{\"ok\":true,\"stop\":%d,\"start\":%d}",
			 stopped, started);
		send_line(out);
		return;
	}

	if (strstr(line, "\"btaddr\"") != NULL) {
		char addr[BT_ADDR_LE_STR_LEN] = "none";
		bt_addr_le_t addrs[CONFIG_BT_ID_MAX];
		size_t count = ARRAY_SIZE(addrs);
		char out[128];

		bt_id_get(addrs, &count);
		if (count > 0) {
			bt_addr_le_to_str(&addrs[0], addr, sizeof(addr));
		}
		snprintf(out, sizeof(out), "{\"ok\":true,\"addr\":\"%s\",\"ready\":%d}",
			 addr, bt_is_ready() ? 1 : 0);
		send_line(out);
		return;
	}

	if (strstr(line, "\"transport\"") != NULL) {
		if (strstr(line, "\"usb\"") != NULL) {
			hid_set_transport(HID_TX_USB);
		} else if (strstr(line, "\"ble\"") != NULL) {
			hid_set_transport(HID_TX_BLE);
		} else {
			hid_set_transport(HID_TX_AUTO);
		}
		send_line("{\"ok\":true}");
		return;
	}

	if (strstr(line, "\"run_macro\"") != NULL) {
		const char *p = strstr(line, "\"id\"");
		char out[64];
		int id = -1;

		if (p != NULL) {
			p = strchr(p, ':');
			if (p != NULL) {
				id = atoi(p + 1);
			}
		}

		if (id < 0 || id >= g_cfg.macro_count) {
			send_err("macro_id");
			return;
		}

		macro_start(&g_cfg.macros[id]);
		snprintf(out, sizeof(out), "{\"ok\":true,\"id\":%d}", id);
		send_line(out);
		return;
	}

	if (strstr(line, "\"test\"") != NULL) {
		char out[96];

		actions_tap(&g_cfg.press);
		snprintf(out, sizeof(out),
			 "{\"ok\":true,\"ready\":%d,\"hid_rc\":%d}",
			 hid_ready() ? 1 : 0, hid_last_error());
		send_line(out);
		return;
	}

	if (strstr(line, "\"set_cfg\"") != NULL) {
		config_t tmp;
		const char *err = "bad";
		int rc;

		if (!cfg_from_json(line, &tmp, &err)) {
			send_err(err);
			return;
		}

		rc = store_save(&tmp);
		if (rc != 0) {
			send_err("flash");
			return;
		}

		g_cfg = tmp;
		send_cfg();
		return;
	}

	send_err("bad_cmd");
}

static void proto_thread(void *a, void *b, void *c)
{
	char line[LINE_MAX];
	size_t pos = 0;
	uint8_t ch;

	ARG_UNUSED(a);
	ARG_UNUSED(b);
	ARG_UNUSED(c);

	while (true) {
		struct event_msg ev;

		/* Events are queued by BT/pedal threads; this thread is the
		 * only one that writes to the CDC port. */
		while (k_msgq_get(&event_q, &ev, K_NO_WAIT) == 0) {
			send_line(ev.line);
		}

		if (ring_buf_get(&rx_ring, &ch, 1) != 1) {
			k_msleep(10);
			continue;
		}

		if (ch == '\n' || ch == '\r') {
			if (pos > 0) {
				line[pos] = '\0';
				handle_line(line);
				pos = 0;
			}
			continue;
		}

		if (pos < sizeof(line) - 1) {
			line[pos++] = (char)ch;
		} else {
			pos = 0;
			send_err("line_too_long");
		}
	}
}

void proto_event_conn(int up, int reason)
{
	struct event_msg msg;

	snprintf(msg.line, sizeof(msg.line),
		 "{\"ev\":\"conn\",\"up\":%d,\"reason\":%d}", up, reason);
	(void)k_msgq_put(&event_q, &msg, K_NO_WAIT);
}

void proto_event_pedal(bool is_pressed)
{
	struct event_msg msg;

	snprintf(msg.line, sizeof(msg.line),
		 "{\"ev\":\"pedal\",\"state\":%d,\"t\":%u,\"slot\":%u}",
		 is_pressed ? 1 : 0, (unsigned int)k_uptime_get_32(),
		 g_cfg.active_slot);
	(void)k_msgq_put(&event_q, &msg, K_NO_WAIT);
}

int proto_init(void)
{
	cdc = usb_cdc_dev();
	if (!cdc || !device_is_ready(cdc)) {
		return -ENODEV;
	}

	(void)uart_irq_rx_disable(cdc);
	(void)uart_irq_tx_disable(cdc);
	uart_irq_callback_user_data_set(cdc, cdc_irq, NULL);
	uart_irq_rx_enable(cdc);

	return 0;
}

K_THREAD_DEFINE(proto_thread_id, 20480, proto_thread, NULL, NULL, NULL, 7, 0, 0);
