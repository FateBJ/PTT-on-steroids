/*
 * SPDX-License-Identifier: Apache-2.0
 */

#ifndef PTT_HID_H_
#define PTT_HID_H_

#include <stdbool.h>
#include <stdint.h>

/* HID keyboard usages used by the firmware itself. */
#define HID_USAGE_F13 0x68

int hid_init(void);
bool hid_ready(void);

int hid_keyboard(uint8_t mods, uint8_t usage);
int hid_keyboard_state(uint8_t mods, const uint8_t keys[6]);
int hid_mouse(uint8_t buttons, int8_t dx, int8_t dy, int8_t wheel);
int hid_consumer(uint16_t usage);
int hid_last_error(void);

enum hid_transport { HID_TX_AUTO = 0, HID_TX_USB = 1, HID_TX_BLE = 2 };
void hid_set_transport(enum hid_transport t);
int hid_get_transport(void);

#endif /* PTT_HID_H_ */
