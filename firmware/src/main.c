/*
 * SPDX-License-Identifier: Apache-2.0
 */

#include <zephyr/device.h>
#include <zephyr/drivers/gpio.h>
#include <zephyr/drivers/watchdog.h>
#include <zephyr/kernel.h>

#include "ble.h"
#include "cfg.h"
#include "hid.h"
#include "hosts.h"
#include "pedal.h"
#include "proto.h"
#include "store.h"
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
 * Bring-up signalling: the absolute value of the error code is reported as
 * tens of long blinks followed by units of short blinks, then the pattern
 * repeats after a pause.
 */
static void fail_loop(int err)
{
	int code = err < 0 ? -err : err;
	int tens;
	int units;

	if (code > 99) {
		code = 99;
	}

	tens = code / 10;
	units = code % 10;

	while (true) {
		blink(tens, 500, 300);
		k_msleep(700);
		blink(units, 150, 250);
		k_msleep(2000);
	}
}

static const struct device *wdt_dev = DEVICE_DT_GET(DT_NODELABEL(wdt0));
static int wdt_channel = -1;

static void wdt_feed_thread(void *a, void *b, void *c)
{
	ARG_UNUSED(a);
	ARG_UNUSED(b);
	ARG_UNUSED(c);

	while (true) {
		if (wdt_channel >= 0) {
			(void)wdt_feed(wdt_dev, wdt_channel);
		}
		k_msleep(2000);
	}
}

K_THREAD_DEFINE(wdt_feed_id, 1024, wdt_feed_thread, NULL, NULL, NULL, 12, 0, 0);

static void watchdog_start(void)
{
	struct wdt_timeout_cfg cfg = {
		.window = { .min = 0U, .max = 10000U },
		.callback = NULL,
		.flags = WDT_FLAG_RESET_SOC,
	};
	int channel;

	if (!device_is_ready(wdt_dev)) {
		return;
	}

	channel = wdt_install_timeout(wdt_dev, &cfg);
	if (channel < 0) {
		return;
	}

	if (wdt_setup(wdt_dev, 0) < 0) {
		return;
	}

	wdt_channel = channel;
}

int main(void)
{
	int err;

	watchdog_start();

	(void)leds_init();

	/* Two quick blinks: the application is running. */
	blink(2, 150, 150);

	if (store_init() != 0 || store_load(&g_cfg) != 0) {
		cfg_defaults(&g_cfg);
	}

	(void)hosts_init();

	int hid_err;
	int ble_err;

	/* HID must be registered before the USB classes are enumerated. */
	hid_err = hid_init();

	/* USB is still useful without HID: configuration must stay reachable. */
	err = usb_init(hid_err == 0);
	if (err) {
		fail_loop(err);
	}

	/* BLE is optional: USB remains usable if the radio fails. */
	ble_err = ble_init();

	/* The pedal and the protocol are not fatal: USB may still be usable. */
	(void)pedal_init();
	(void)proto_init();
	proto_set_hid_status(hid_err);
	proto_set_ble_status(ble_err);
	pedal_start();

	/* Steady light: USB initialised, the device is up. */
	gpio_pin_set_dt(&led_status, 1);

	return 0;
}
