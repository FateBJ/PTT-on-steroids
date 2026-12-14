/*
 * SPDX-License-Identifier: Apache-2.0
 *
 * One HID interface with three top-level collections:
 *   report ID 1 - keyboard (modifiers + 6 keys)
 *   report ID 2 - mouse    (5 buttons + relative X/Y + wheel)
 *   report ID 3 - consumer (16-bit usage)
 */

#ifndef PTT_HID_REPORT_DESC_H_
#define PTT_HID_REPORT_DESC_H_

#include <stdint.h>

#define HID_REPORT_ID_KEYBOARD 1
#define HID_REPORT_ID_MOUSE    2
#define HID_REPORT_ID_CONSUMER 3

static const uint8_t hid_report_desc[] = {
	/* Keyboard */
	0x05, 0x01,       /* Usage Page (Generic Desktop) */
	0x09, 0x06,       /* Usage (Keyboard) */
	0xA1, 0x01,       /* Collection (Application) */
	0x85, HID_REPORT_ID_KEYBOARD,
	0x05, 0x07,       /*   Usage Page (Keyboard/Keypad) */
	0x19, 0xE0,       /*   Usage Minimum (224) */
	0x29, 0xE7,       /*   Usage Maximum (231) */
	0x15, 0x00,       /*   Logical Minimum (0) */
	0x25, 0x01,       /*   Logical Maximum (1) */
	0x75, 0x01,       /*   Report Size (1) */
	0x95, 0x08,       /*   Report Count (8) */
	0x81, 0x02,       /*   Input (Data,Var,Abs) */
	0x95, 0x01,       /*   Report Count (1) */
	0x75, 0x08,       /*   Report Size (8) */
	0x81, 0x01,       /*   Input (Const) */
	0x95, 0x06,       /*   Report Count (6) */
	0x75, 0x08,       /*   Report Size (8) */
	0x15, 0x00,       /*   Logical Minimum (0) */
	0x26, 0xFF, 0x00, /*   Logical Maximum (255) */
	0x05, 0x07,       /*   Usage Page (Keyboard/Keypad) */
	0x19, 0x00,       /*   Usage Minimum (0) */
	0x2A, 0xFF, 0x00, /*   Usage Maximum (255) */
	0x81, 0x00,       /*   Input (Data,Array) */
	0xC0,             /* End Collection */

	/* Mouse */
	0x05, 0x01,       /* Usage Page (Generic Desktop) */
	0x09, 0x02,       /* Usage (Mouse) */
	0xA1, 0x01,       /* Collection (Application) */
	0x85, HID_REPORT_ID_MOUSE,
	0x09, 0x01,       /*   Usage (Pointer) */
	0xA1, 0x00,       /*   Collection (Physical) */
	0x05, 0x09,       /*     Usage Page (Button) */
	0x19, 0x01,       /*     Usage Minimum (1) */
	0x29, 0x05,       /*     Usage Maximum (5) */
	0x15, 0x00,       /*     Logical Minimum (0) */
	0x25, 0x01,       /*     Logical Maximum (1) */
	0x95, 0x05,       /*     Report Count (5) */
	0x75, 0x01,       /*     Report Size (1) */
	0x81, 0x02,       /*     Input (Data,Var,Abs) */
	0x95, 0x01,       /*     Report Count (1) */
	0x75, 0x03,       /*     Report Size (3) */
	0x81, 0x01,       /*     Input (Const) */
	0x05, 0x01,       /*     Usage Page (Generic Desktop) */
	0x09, 0x30,       /*     Usage (X) */
	0x09, 0x31,       /*     Usage (Y) */
	0x09, 0x38,       /*     Usage (Wheel) */
	0x15, 0x81,       /*     Logical Minimum (-127) */
	0x25, 0x7F,       /*     Logical Maximum (127) */
	0x75, 0x08,       /*     Report Size (8) */
	0x95, 0x03,       /*     Report Count (3) */
	0x81, 0x06,       /*     Input (Data,Var,Rel) */
	0xC0,             /*   End Collection */
	0xC0,             /* End Collection */

	/* Consumer control */
	0x05, 0x0C,       /* Usage Page (Consumer) */
	0x09, 0x01,       /* Usage (Consumer Control) */
	0xA1, 0x01,       /* Collection (Application) */
	0x85, HID_REPORT_ID_CONSUMER,
	0x15, 0x00,       /*   Logical Minimum (0) */
	0x26, 0xFF, 0x03, /*   Logical Maximum (1023) */
	0x19, 0x00,       /*   Usage Minimum (0) */
	0x2A, 0xFF, 0x03, /*   Usage Maximum (1023) */
	0x75, 0x10,       /*   Report Size (16) */
	0x95, 0x01,       /*   Report Count (1) */
	0x81, 0x00,       /*   Input (Data,Array) */
	0xC0,             /* End Collection */
};

#endif /* PTT_HID_REPORT_DESC_H_ */
