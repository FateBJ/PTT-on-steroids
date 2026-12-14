/*
 * SPDX-License-Identifier: Apache-2.0
 */

#ifndef PTT_USB_H_
#define PTT_USB_H_

#include <zephyr/device.h>

int usb_init(void);

/* CDC ACM device used for the configuration protocol. */
const struct device *usb_cdc_dev(void);

#endif /* PTT_USB_H_ */
