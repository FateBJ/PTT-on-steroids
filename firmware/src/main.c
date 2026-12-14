/*
 * SPDX-License-Identifier: Apache-2.0
 */

#include <zephyr/device.h>
#include <zephyr/drivers/gpio.h>
#include <zephyr/kernel.h>

#include "hid.h"
#include "pedal.h"
#include "proto.h"
#include "usb.h"

static const struct gpio_dt_spec led_status =
	GPIO_DT_SPEC_GET(DT_ALIAS(led0), gpios);

static const struct gpio_dt_spec led_slot1 =
	GPIO_DT_SPEC_GET(DT_ALIAS(led_slot1), gpios);
static const struct gpio_dt_spec led_slot2 =
	GPIO_DT_SPEC_GET(DT_ALIAS(led_slot2), gpios);
static const struct gpio_dt_spec led_slot3 =
	GPIO_DT_SPEC_GET(DT_ALIAS(led_slot3), gpios);

static int leds_init(void)
{
	const struct gpio_dt_spec *leds[] = { &led_slot1, &led_slot2, &led_slot3 };
	int err;

	err = gpio_pin_configure_dt(&led_status, GPIO_OUTPUT_INACTIVE);
	if (err) {
		return err;
	}

	for (size_t i = 0; i < ARRAY_SIZE(leds); i++) {
		if (!gpio_is_ready_dt(leds[i])) {
			return -ENODEV;
		}
		err = gpio_pin_configure_dt(leds[i], GPIO_OUTPUT_INACTIVE);
		if (err) {
			return err;
		}
	}

	return 0;
}

static void blink(int count, int on_ms, int off_ms)
{
	for (int i = 0; i < count; i++) {
		gpio_pin_set_dt(&led_status, 1);
		k_msleep(on_ms);
		gpio_pin_set_dt(&led_status, 0);
		k_msleep(off_ms);
	}
}

/*
 * Bring-up signalling: the absolute value of the error code is reported as a
 * number of long blinks, followed by a pause, then the pattern repeats.
 */
static void fail_loop(int err)
{
	int count = err < 0 ? -err : err;

	if (count < 1) {
		count = 1;
	}
	if (count > 10) {
		count = 10;
	}

	while (true) {
		blink(count, 400, 400);
		k_msleep(2000);
	}
}

int main(void)
{
	int err;

	(void)leds_init();

	/* Two quick blinks: the application is running. */
	blink(2, 150, 150);

	/* HID must be registered before the USB classes are enumerated. */
	err = hid_init();
	if (err) {
		fail_loop(err);
	}

	err = usb_init();
	if (err) {
		fail_loop(err);
	}

	/* The pedal and the protocol are not fatal: USB may still be usable. */
	(void)pedal_init();
	(void)proto_init();

	/* Steady light: USB initialised, the device is up. */
	gpio_pin_set_dt(&led_status, 1);

	return 0;
}
