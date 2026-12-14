/*
 * SPDX-License-Identifier: Apache-2.0
 */

#include "pedal.h"

#include <zephyr/device.h>
#include <zephyr/drivers/gpio.h>
#include <zephyr/kernel.h>
#include <zephyr/logging/log.h>

#include "hid.h"
#include "proto.h"

LOG_MODULE_REGISTER(ptt_pedal, LOG_LEVEL_INF);

/* Provisional pin assignment, see boards/promicro_nrf52840_nrf52840_uf2.overlay */
#define PEDAL_GPIO_NODE DT_NODELABEL(gpio0)
#define PEDAL_PIN       6

#define POLL_MS      5
#define DEBOUNCE_MS  8
#define MAX_HOLD_MS  180000

static const struct device *const gpio = DEVICE_DT_GET(PEDAL_GPIO_NODE);

static bool pressed;

bool pedal_is_pressed(void)
{
	return pressed;
}

int pedal_init(void)
{
	if (!device_is_ready(gpio)) {
		return -ENODEV;
	}

	return gpio_pin_configure(gpio, PEDAL_PIN,
				  GPIO_INPUT | GPIO_PULL_UP | GPIO_ACTIVE_LOW);
}

static void on_press(void)
{
	LOG_INF("pedal pressed");
	pressed = true;
	(void)hid_keyboard(0, HID_USAGE_F13);
	proto_event_pedal(true);
}

static void on_release(void)
{
	LOG_INF("pedal released");
	pressed = false;
	(void)hid_keyboard(0, 0);
	proto_event_pedal(false);
}

static void pedal_thread(void *a, void *b, void *c)
{
	bool raw;
	uint32_t held_ms = 0;
	uint32_t stable_ms = 0;

	ARG_UNUSED(a);
	ARG_UNUSED(b);
	ARG_UNUSED(c);

	while (true) {
		raw = gpio_pin_get(gpio, PEDAL_PIN) > 0;

		if (raw == pressed) {
			stable_ms = 0;
			if (raw) {
				held_ms += POLL_MS;
				if (held_ms >= MAX_HOLD_MS) {
					on_release();
					held_ms = 0;
				}
			}
		} else {
			stable_ms += POLL_MS;
			if (stable_ms >= DEBOUNCE_MS) {
				if (raw) {
					on_press();
					held_ms = 0;
				} else {
					on_release();
				}
				stable_ms = 0;
			}
		}

		k_msleep(POLL_MS);
	}
}

K_THREAD_DEFINE(pedal_thread_id, 2048, pedal_thread, NULL, NULL, NULL, 6, 0, 0);
