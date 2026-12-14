/*
 * SPDX-License-Identifier: Apache-2.0
 */

#include "usb.h"

#include <zephyr/device.h>
#include <zephyr/drivers/uart.h>
#include <zephyr/usb/bos.h>
#include <zephyr/usb/usbd.h>

#include "proto.h"

/*
 * TODO: request a real PID from pid.codes before publishing binaries.
 * Zephyr's VID is used here for development only.
 */
#define PTT_USB_VID 0x2FE3
#define PTT_USB_PID 0x0002

USBD_DEVICE_DEFINE(ptt_usbd,
		   DEVICE_DT_GET(DT_NODELABEL(zephyr_udc0)),
		   PTT_USB_VID, PTT_USB_PID);

USBD_DESC_LANG_DEFINE(ptt_lang);
USBD_DESC_MANUFACTURER_DEFINE(ptt_mfr, "PTT on Steroids");
USBD_DESC_PRODUCT_DEFINE(ptt_product, "PTT Pedal");
IF_ENABLED(CONFIG_HWINFO, (USBD_DESC_SERIAL_NUMBER_DEFINE(ptt_sn)));

USBD_DESC_CONFIG_DEFINE(fs_cfg_desc, "FS Configuration");
USBD_CONFIGURATION_DEFINE(ptt_fs_config, 0, 250, &fs_cfg_desc);

static const char *blocklist[] = {
	"dfu_dfu",
	NULL,
	NULL,
};

static const struct device *const cdc_dev =
	DEVICE_DT_GET_ONE(zephyr_cdc_acm_uart);

static void usbd_msg_cb(struct usbd_context *const ctx,
			const struct usbd_msg *msg)
{
	ARG_UNUSED(ctx);

	if (msg->type == USBD_MSG_CDC_ACM_CONTROL_LINE_STATE) {
		uint32_t dtr = 0;

		(void)uart_line_ctrl_get(msg->dev, UART_LINE_CTRL_DTR, &dtr);
		proto_set_dtr(dtr != 0);
	}
}

int usb_init(bool with_hid)
{
	int err;

	if (!with_hid) {
		/* Keep the HID class out of the configuration if registration failed. */
		blocklist[1] = "hid_dev_0";
	}

	err = usbd_add_descriptor(&ptt_usbd, &ptt_lang);
	if (err) {
		return err;
	}

	err = usbd_add_descriptor(&ptt_usbd, &ptt_mfr);
	if (err) {
		return err;
	}

	err = usbd_add_descriptor(&ptt_usbd, &ptt_product);
	if (err) {
		return err;
	}

	IF_ENABLED(CONFIG_HWINFO, (
		err = usbd_add_descriptor(&ptt_usbd, &ptt_sn);
		if (err) {
			return err;
		}
	));

	err = usbd_add_configuration(&ptt_usbd, USBD_SPEED_FS, &ptt_fs_config);
	if (err) {
		return err;
	}

	err = usbd_register_all_classes(&ptt_usbd, USBD_SPEED_FS, 1, blocklist);
	if (err) {
		return err;
	}

	/* CDC ACM is a multi-interface class, so an IAD triple is required. */
	err = usbd_device_set_code_triple(&ptt_usbd, USBD_SPEED_FS,
					  USB_BCC_MISCELLANEOUS, 0x02, 0x01);
	if (err) {
		return err;
	}

	err = usbd_msg_register_cb(&ptt_usbd, usbd_msg_cb);
	if (err) {
		return err;
	}

	err = usbd_init(&ptt_usbd);
	if (err) {
		return err;
	}

	return usbd_enable(&ptt_usbd);
}

const struct device *usb_cdc_dev(void)
{
	return cdc_dev;
}
