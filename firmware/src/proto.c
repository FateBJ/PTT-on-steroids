/*
 * SPDX-License-Identifier: Apache-2.0
 */

#include "proto.h"

#include <stdio.h>
#include <string.h>

#include <zephyr/device.h>
#include <zephyr/drivers/uart.h>
#include <zephyr/kernel.h>
#include <zephyr/sys/ring_buffer.h>

#include "usb.h"

#define RX_RING_SIZE 1024
#define LINE_MAX    512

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

static void reply(const char *line)
{
	const char *p;

	if (cdc == NULL) {
		return;
	}

	/*
	 * uart_tx() ends up in cdc_acm_fifo_fill(), which only accepts calls
	 * from the driver work queue and silently drops data from any other
	 * context. uart_poll_out() is context independent.
	 */
	for (p = line; *p != '\0'; p++) {
		uart_poll_out(cdc, (unsigned char)*p);
	}
	uart_poll_out(cdc, (unsigned char)'\n');
}

static void handle_line(char *line)
{
	if (line[0] != '{') {
		return; /* diagnostic output, not a command */
	}

	dtr = true;

	if (strstr(line, "\"hello\"") != NULL || strstr(line, "\"info\"") != NULL) {
		char out[160];

		snprintf(out, sizeof(out),
			 "{\"ok\":true,\"proto\":1,\"fw\":\"0.1.0\","
			 "\"hw\":\"promicro_nrf52840\",\"hid\":%d,\"hid_err\":%d,"
			 "\"caps\":[\"hid\",\"usb\",\"cdc\"]}",
			 hid_err == 0 ? 1 : 0, hid_err);
		reply(out);
	} else if (strstr(line, "\"ping\"") != NULL) {
		char out[64];

		snprintf(out, sizeof(out), "{\"ok\":true,\"t\":%u}",
			 (unsigned int)k_uptime_get_32());
		reply(out);
	} else {
		reply("{\"ok\":false,\"err\":\"bad_cmd\"}");
	}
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
			pos = 0; /* drop overlong line */
			reply("{\"ok\":false,\"err\":\"line_too_long\"}");
		}
	}
}

void proto_event_pedal(bool is_pressed)
{
	char out[96];

	if (!dtr) {
		return;
	}

	snprintf(out, sizeof(out),
		 "{\"ev\":\"pedal\",\"state\":%d,\"t\":%u,\"slot\":0}",
		 is_pressed ? 1 : 0, (unsigned int)k_uptime_get_32());
	reply(out);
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

K_THREAD_DEFINE(proto_thread_id, 4096, proto_thread, NULL, NULL, NULL, 7, 0, 0);
