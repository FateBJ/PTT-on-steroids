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

#include <stddef.h>
#include <stdint.h>

#define HID_REPORT_ID_KEYBOARD 1
#define HID_REPORT_ID_MOUSE    2
#define HID_REPORT_ID_CONSUMER 3

extern const uint8_t hid_report_desc[];
extern const size_t hid_report_desc_len;

#endif /* PTT_HID_REPORT_DESC_H_ */
