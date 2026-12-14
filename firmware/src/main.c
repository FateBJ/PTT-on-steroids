/*
 * SPDX-License-Identifier: Apache-2.0
 */

#include <zephyr/device.h>
#include <zephyr/drivers/gpio.h>
#include <zephyr/kernel.h>
#include <zephyr/logging/log.h>

#include "hid.h"
#include "pedal.h"
#include "proto.h"
#include "usb.h"

LOG_MODULE_REGISTER(main, LOG_LEVEL_INF);

static const struct gpio_dt_spec led_slot1 =
	GPIO_DT_SPEC_GET(DT_ALIAS(led_slot1), gpios);
static const struct gpio_dt_spec led_slot2 =
	GPIO_DT_SPEC_GET(DT_ALIAS(led_slot2), gpios);
static const struct gpio_dt_spec led_slot3 =
	GPIO_DT_SPEC_GET(DT_ALIAS(led_slot3), gpios);

static int leds_init(void)
{
	const struct gpio_dt_spec *leds[] = { &led_slot1, &led_slot2, &led_slot3 };

	for (size_t i = 0; i < ARRAY_SIZE(leds); i++) {
		if (!gpio_is_ready_dt(leds[i])) {
			return -ENODEV;
		}
		if (gpio_pin_configure_dt(leds[i], GPIO_OUTPUT_INACTIVE) != 0) {
			return -EIO;
		}
	}

	return 0;
}

int main(void)
{
	int err;

	err = leds_init();
	if (err) {
		LOG_ERR("LED init failed: %d", err);
	}

	/* HID must be registered before the USB classes are enumerated. */
	err = hid_init();
	if (err) {
		LOG_ERR("HID init failed: %d", err);
		return 0;
	}

	err = usb_init();
	if (err) {
		LOG_ERR("USB init failed: %d", err);
		return 0;
	}

	err = pedal_init();
	if (err) {
		LOG_ERR("Pedal init failed: %d", err);
	}

	err = proto_init();
	if (err) {
		LOG_ERR("Protocol init failed: %d", err);
	}

	LOG_INF("PTT Pedal %s ready", "0.1.0");

	return 0;
}
