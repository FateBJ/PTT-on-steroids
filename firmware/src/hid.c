/*
 * SPDX-License-Identifier: Apache-2.0
 */

#include "hid.h"

#include <string.h>

#include <zephyr/device.h>
#include <zephyr/sys/atomic.h>
#include <zephyr/usb/class/usbd_hid.h>

#include "ble.h"
#include "hid_report_desc.h"
#include "hosts.h"

static const struct device *const hid_dev = DEVICE_DT_GET_ONE(zephyr_hid_device);
static atomic_t hid_active;
static atomic_t hid_last_err;
static int hid_tx = HID_TX_AUTO;

static void hid_iface_ready(const struct device *dev, const bool ready)
{
	ARG_UNUSED(dev);
	atomic_set(&hid_active, ready ? 1 : 0);
}

static int hid_get_report(const struct device *dev, const uint8_t type,
			  const uint8_t id, const uint16_t len, uint8_t *const buf)
{
	ARG_UNUSED(dev);
	ARG_UNUSED(type);
	ARG_UNUSED(id);
	ARG_UNUSED(len);
	ARG_UNUSED(buf);

	return 0;
}

static const struct hid_device_ops hid_ops = {
	.iface_ready = hid_iface_ready,
	.get_report = hid_get_report,
};

int hid_init(void)
{
	if (!device_is_ready(hid_dev)) {
		return -ENODEV;
	}

	return hid_device_register(hid_dev, hid_report_desc,
				   hid_report_desc_len, &hid_ops);
}

bool hid_ready(void)
{
	return atomic_get(&hid_active) != 0;
}

static int hid_send(uint8_t report_id, const uint8_t *data, size_t len)
{
	uint8_t buf[16] __aligned(4);
	int rc;

	bool ble_up = ble_connected();
	bool slot_has_peer = hosts_peer_valid(hosts_active());
	bool use_ble = (hid_tx == HID_TX_BLE) ||
		       (hid_tx == HID_TX_AUTO && (ble_up || slot_has_peer));
	bool use_usb = (hid_tx == HID_TX_USB) ||
		       (hid_tx == HID_TX_AUTO && !use_ble && hid_ready());

	if (use_ble) {
		return ble_hid_report(report_id, data, len);
	}

	if (use_usb && hid_ready()) {
		if (len + 1U > sizeof(buf)) {
			rc = -EINVAL;
		} else {
			buf[0] = report_id;
			memcpy(&buf[1], data, len);
			rc = hid_device_submit_report(hid_dev,
						      (uint16_t)(len + 1U), buf);
		}
	} else {
		/* No USB host: use the BLE HID service (data without report ID). */
		rc = ble_hid_report(report_id, data, len);
	}

	atomic_set(&hid_last_err, rc);

	return rc;
}

int hid_last_error(void)
{
	return (int)atomic_get(&hid_last_err);
}

void hid_set_transport(enum hid_transport t)
{
	hid_tx = t;
}

int hid_get_transport(void)
{
	return hid_tx;
}

int hid_keyboard_state(uint8_t mods, const uint8_t keys[6])
{
	uint8_t report[8] = { mods, 0 };

	memcpy(&report[2], keys, 6);

	return hid_send(HID_REPORT_ID_KEYBOARD, report, sizeof(report));
}

int hid_keyboard(uint8_t mods, uint8_t usage)
{
	uint8_t keys[6] = { usage, 0, 0, 0, 0, 0 };

	return hid_keyboard_state(mods, keys);
}

int hid_mouse(uint8_t buttons, int8_t dx, int8_t dy, int8_t wheel)
{
	uint8_t report[4] = { buttons, (uint8_t)dx, (uint8_t)dy, (uint8_t)wheel };

	return hid_send(HID_REPORT_ID_MOUSE, report, sizeof(report));
}

static const uint16_t consumer_usages[16] = {
	0x0B5, 0x0B6, 0x0B7, 0x0CD, 0x0E2, 0x0E9, 0x0EA, 0x06F,
	0x070, 0x181, 0x18A, 0x192, 0x194, 0x221, 0x223, 0x224,
};

int hid_consumer(uint16_t usage)
{
	uint16_t bits = 0;
	uint8_t report[2];

	if (usage != 0) {
		for (int i = 0; i < 16; i++) {
			if (consumer_usages[i] == usage) {
				bits |= BIT(i);
			}
		}

		if (bits == 0) {
			return -EINVAL;
		}
	}

	report[0] = (uint8_t)(bits & 0xFF);
	report[1] = (uint8_t)(bits >> 8);

	return hid_send(HID_REPORT_ID_CONSUMER, report, sizeof(report));
}
