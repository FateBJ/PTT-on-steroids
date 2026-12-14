/*
 * SPDX-License-Identifier: Apache-2.0
 */

#include "proto.h"

#include <stdio.h>
#include <string.h>

#include <zephyr/device.h>
#include <zephyr/drivers/uart.h>
#include <zephyr/kernel.h>
#include <zephyr/sys/reboot.h>

#include <nrf.h>
#include <zephyr/sys/ring_buffer.h>

#include "actions.h"
#include "cfg.h"
#include "hid.h"
#include "store.h"
#include "usb.h"

#define RX_RING_SIZE 4096
#define LINE_MAX    1024
#define REPLY_MAX   768

RING_BUF_DECLARE(rx_ring, RX_RING_SIZE);

static const struct device *cdc;
static bool dtr;
static int hid_err;

void proto_set_dtr(bool on)
{
	dtr = on;
}

void proto_set_hid_status(int err)
{
	hid_err = err;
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
	char out[192];

	snprintf(out, sizeof(out),
		 "{\"ok\":true,\"proto\":1,\"fw\":\"0.2.0\","
		 "\"hw\":\"promicro_nrf52840\",\"hid\":%d,\"hid_err\":%d,"
		 "\"ready\":%d,\"slot\":%u,\"caps\":[\"hid\",\"usb\",\"cdc\",\"cfg\"]}",
		 hid_err == 0 ? 1 : 0, hid_err, hid_ready() ? 1 : 0, g_cfg.active_slot);
	send_line(out);
}

static void send_cfg(void)
{
	char body[REPLY_MAX - 160];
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

void proto_event_pedal(bool is_pressed)
{
	char out[96];

	snprintf(out, sizeof(out),
		 "{\"ev\":\"pedal\",\"state\":%d,\"t\":%u,\"slot\":%u}",
		 is_pressed ? 1 : 0, (unsigned int)k_uptime_get_32(),
		 g_cfg.active_slot);
	send_line(out);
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

K_THREAD_DEFINE(proto_thread_id, 8192, proto_thread, NULL, NULL, NULL, 7, 0, 0);
