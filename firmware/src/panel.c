/*
 * SPDX-License-Identifier: Apache-2.0
 *
 * Host selection button and the three slot LEDs.
 */

#include "panel.h"

#include <zephyr/device.h>
#include <zephyr/drivers/gpio.h>
#include <zephyr/kernel.h>

#include "ble.h"
#include "hosts.h"

/* D0 on the Pro Micro header. */
#define BTN_NODE    DT_NODELABEL(gpio0)
#define BTN_PIN     8

#define POLL_MS      10
#define DEBOUNCE_MS  20
#define PAIR_HOLD_MS 3000

static const struct device *const gpio = DEVICE_DT_GET(BTN_NODE);

static bool btn_pressed;

static const struct gpio_dt_spec leds[PTT_HOST_COUNT] = {
	GPIO_DT_SPEC_GET(DT_ALIAS(led_slot1), gpios),
	GPIO_DT_SPEC_GET(DT_ALIAS(led_slot2), gpios),
	GPIO_DT_SPEC_GET(DT_ALIAS(led_slot3), gpios),
};

static void panel_thread(void *a, void *b, void *c)
{
	bool last = false;
	bool stable = false;
	bool long_fired = false;
	uint32_t stable_ms = 0;
	uint32_t held_ms = 0;
	uint32_t tick = 0;

	ARG_UNUSED(a);
	ARG_UNUSED(b);
	ARG_UNUSED(c);

	(void)gpio_pin_configure(gpio, BTN_PIN,
				 GPIO_INPUT | GPIO_PULL_UP | GPIO_ACTIVE_LOW);

	for (int i = 0; i < PTT_HOST_COUNT; i++) {
		(void)gpio_pin_configure_dt(&leds[i], GPIO_OUTPUT_INACTIVE);
	}

	while (true) {
		bool raw = gpio_pin_get(gpio, BTN_PIN) > 0;

		btn_pressed = raw;

		if (raw != last) {
			last = raw;
			stable_ms = 0;
		} else if (stable_ms < DEBOUNCE_MS) {
			stable_ms += POLL_MS;
			if (stable_ms >= DEBOUNCE_MS && stable != raw) {
				stable = raw;
				if (raw) {
					held_ms = 0;
					long_fired = false;
				} else {
					if (!long_fired && held_ms >= 50) {
						hosts_next();
					}
					long_fired = false;
					held_ms = 0;
				}
			}
		}

		if (stable) {
			held_ms += POLL_MS;
			if (!long_fired && held_ms >= PAIR_HOLD_MS) {
				long_fired = true;
				hosts_pair(hosts_active());
			}
		}

		bool connected = ble_connected();
		bt_addr_le_t peer;
		uint8_t active = hosts_active();
		bool has_peer = hosts_peer(active, &peer);

		for (int i = 0; i < PTT_HOST_COUNT; i++) {
			bool on = false;

			if (i == active) {
				if (connected) {
					on = true;
				} else if (hosts_pairing_active()) {
					on = ((tick / 100U) % 2U) == 0U;
				} else if (has_peer) {
					on = ((tick / 500U) % 2U) == 0U;
				} else {
					on = ((tick / 100U) % 2U) == 0U;
				}
			}

			(void)gpio_pin_set_dt(&leds[i], on);
		}

		tick += POLL_MS;
		k_msleep(POLL_MS);
	}
}

bool panel_button_pressed(void)
{
	return btn_pressed;
}

K_THREAD_DEFINE(panel_thread_id, 2048, panel_thread, NULL, NULL, NULL, 5, 0, 0);
