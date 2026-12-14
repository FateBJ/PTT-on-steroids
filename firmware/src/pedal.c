/*
 * SPDX-License-Identifier: Apache-2.0
 */

#include "pedal.h"

#include <zephyr/device.h>
#include <zephyr/drivers/gpio.h>
#include <zephyr/kernel.h>

#include "actions.h"
#include "cfg.h"
#include "proto.h"
#include <zephyr/sys/util.h>

/* Provisional pin assignment, see boards/promicro_nrf52840_nrf52840_uf2.overlay */
#define PEDAL_GPIO_NODE DT_NODELABEL(gpio0)
#define PEDAL_PIN       6

#define POLL_MS      5

static const struct device *const gpio = DEVICE_DT_GET(PEDAL_GPIO_NODE);
static K_SEM_DEFINE(cfg_ready, 0, 1);

static bool pressed;

void pedal_start(void)
{
	k_sem_give(&cfg_ready);
}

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
	pressed = true;
	actions_press(&g_cfg.press);
	proto_event_pedal(true);
}

static void on_release(void)
{
	pressed = false;
	actions_release(&g_cfg.release);
	proto_event_pedal(false);
}

static void pedal_thread(void *a, void *b, void *c)
{
	bool raw;
	uint32_t held_ms = 0;
	uint32_t stable_ms = 0;
	uint32_t debounce_ms;
	uint32_t max_hold_ms;

	ARG_UNUSED(a);
	ARG_UNUSED(b);
	ARG_UNUSED(c);

	k_sem_take(&cfg_ready, K_FOREVER);

	debounce_ms = g_cfg.debounce_ms;
	max_hold_ms = g_cfg.max_hold_ms;

	while (true) {
		debounce_ms = MAX(g_cfg.debounce_ms, 2);
		max_hold_ms = g_cfg.max_hold_ms;
		raw = gpio_pin_get(gpio, PEDAL_PIN) > 0;

		if (raw == pressed) {
			stable_ms = 0;
			if (raw && max_hold_ms > 0) {
				held_ms += POLL_MS;
				if (held_ms >= max_hold_ms) {
					on_release();
					held_ms = 0;
				}
			}
		} else {
			stable_ms += POLL_MS;
			if (stable_ms >= debounce_ms) {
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
