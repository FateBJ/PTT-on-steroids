/*
 * SPDX-License-Identifier: Apache-2.0
 */

#ifndef PTT_USB_H_
#define PTT_USB_H_

#include <stdbool.h>

#include <zephyr/device.h>

int usb_init(bool with_hid);

/* CDC ACM device used for the configuration protocol. */
const struct device *usb_cdc_dev(void);

#endif /* PTT_USB_H_ */
