/*
 * SPDX-License-Identifier: Apache-2.0
 */

#include "hid_report_desc.h"

const uint8_t hid_report_desc[] = {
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

	/* Consumer control: bitmap of 16 common media keys */
	0x05, 0x0C,       /* Usage Page (Consumer) */
	0x09, 0x01,       /* Usage (Consumer Control) */
	0xA1, 0x01,       /* Collection (Application) */
	0x85, HID_REPORT_ID_CONSUMER,
	0x15, 0x00,       /*   Logical Minimum (0) */
	0x25, 0x01,       /*   Logical Maximum (1) */
	0x75, 0x01,       /*   Report Size (1) */
	0x95, 0x10,       /*   Report Count (16) */
	0x09, 0xB5,       /*   Scan Next Track */
	0x09, 0xB6,       /*   Scan Previous Track */
	0x09, 0xB7,       /*   Stop */
	0x09, 0xCD,       /*   Play/Pause */
	0x09, 0xE2,       /*   Mute */
	0x09, 0xE9,       /*   Volume Increment */
	0x09, 0xEA,       /*   Volume Decrement */
	0x09, 0x6F,       /*   Brightness Increment */
	0x09, 0x70,       /*   Brightness Decrement */
	0x0A, 0x81, 0x01, /*   AL Word Processor */
	0x0A, 0x8A, 0x01, /*   AL Email Reader */
	0x0A, 0x92, 0x01, /*   AL Calculator */
	0x0A, 0x94, 0x01, /*   AL Local Machine Browser */
	0x0A, 0x21, 0x02, /*   AC Search */
	0x0A, 0x23, 0x02, /*   AC Home */
	0x0A, 0x24, 0x02, /*   AC Back */
	0x81, 0x02,       /*   Input (Data,Var,Abs) */
	0xC0,             /* End Collection */
};


const size_t hid_report_desc_len = sizeof(hid_report_desc);
