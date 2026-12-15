/*
 * SPDX-License-Identifier: Apache-2.0
 *
 * Minimal HID over GATT (HOGP) service with three input reports:
 *   1 keyboard, 2 mouse, 3 consumer control.
 *
 * Upstream Zephyr has no ready-made HIDS service, so the service is defined
 * here directly. Boot protocol is not implemented; hosts use report protocol.
 */

#include "ble.h"

#include <errno.h>

#include <zephyr/kernel.h>
#include <zephyr/settings/settings.h>
#include <zephyr/bluetooth/bluetooth.h>
#include <zephyr/bluetooth/conn.h>
#include <zephyr/bluetooth/gatt.h>
#include <zephyr/bluetooth/uuid.h>

#include <host/keys.h>

#include "hid_report_desc.h"
#include "hosts.h"
#include "proto.h"

static struct bt_conn *conns[PTT_HOST_COUNT];
static atomic_t adv_err;
static atomic_t sec_err = ATOMIC_INIT(0xFF);
static uint8_t protocol_mode = 1; /* 1 = report protocol */

static ssize_t read_hid_info(struct bt_conn *conn, const struct bt_gatt_attr *attr,
			     void *buf, uint16_t len, uint16_t offset)
{
	/* HID version 1.11, country 0, flags: normally connectable */
	static const uint8_t info[4] = { 0x11, 0x01, 0x00, 0x02 };

	return bt_gatt_attr_read(conn, attr, buf, len, offset, info, sizeof(info));
}

static ssize_t read_report_map(struct bt_conn *conn, const struct bt_gatt_attr *attr,
			       void *buf, uint16_t len, uint16_t offset)
{
	return bt_gatt_attr_read(conn, attr, buf, len, offset,
				 hid_report_desc, hid_report_desc_len);
}

static ssize_t read_report(struct bt_conn *conn, const struct bt_gatt_attr *attr,
			   void *buf, uint16_t len, uint16_t offset)
{
	ARG_UNUSED(attr);

	return bt_gatt_attr_read(conn, attr, buf, len, offset, NULL, 0);
}

static ssize_t read_report_ref(struct bt_conn *conn, const struct bt_gatt_attr *attr,
			       void *buf, uint16_t len, uint16_t offset)
{
	return bt_gatt_attr_read(conn, attr, buf, len, offset, attr->user_data, 2);
}

static ssize_t write_ctrl_point(struct bt_conn *conn, const struct bt_gatt_attr *attr,
				const void *buf, uint16_t len, uint16_t offset,
				uint8_t flags)
{
	ARG_UNUSED(conn);
	ARG_UNUSED(attr);
	ARG_UNUSED(buf);
	ARG_UNUSED(offset);
	ARG_UNUSED(flags);

	return len;
}

static ssize_t read_protocol_mode(struct bt_conn *conn, const struct bt_gatt_attr *attr,
				  void *buf, uint16_t len, uint16_t offset)
{
	return bt_gatt_attr_read(conn, attr, buf, len, offset, &protocol_mode, 1);
}

static ssize_t write_protocol_mode(struct bt_conn *conn, const struct bt_gatt_attr *attr,
				   const void *buf, uint16_t len, uint16_t offset,
				   uint8_t flags)
{
	ARG_UNUSED(conn);
	ARG_UNUSED(attr);
	ARG_UNUSED(flags);

	if (offset != 0 || len != 1) {
		return BT_GATT_ERR(BT_ATT_ERR_INVALID_OFFSET);
	}

	protocol_mode = *(const uint8_t *)buf;

	return len;
}

static void ccc_changed(const struct bt_gatt_attr *attr, uint16_t value)
{
	ARG_UNUSED(attr);
	ARG_UNUSED(value);
}

static uint8_t report_ref_keyboard[2] = { HID_REPORT_ID_KEYBOARD, 0x01 };
static uint8_t report_ref_mouse[2] = { HID_REPORT_ID_MOUSE, 0x01 };
static uint8_t report_ref_consumer[2] = { HID_REPORT_ID_CONSUMER, 0x01 };

#define ATTR_REPORT_KB     &hids_svc.attrs[10]
#define ATTR_REPORT_MOUSE  &hids_svc.attrs[14]
#define ATTR_REPORT_CONSUMER &hids_svc.attrs[18]

BT_GATT_SERVICE_DEFINE(hids_svc,
	BT_GATT_PRIMARY_SERVICE(BT_UUID_HIDS),
	BT_GATT_CHARACTERISTIC(BT_UUID_HIDS_INFO, BT_GATT_CHRC_READ,
			       BT_GATT_PERM_READ, read_hid_info, NULL, NULL),
	BT_GATT_CHARACTERISTIC(BT_UUID_HIDS_REPORT_MAP, BT_GATT_CHRC_READ,
			       BT_GATT_PERM_READ, read_report_map, NULL, NULL),
	BT_GATT_CHARACTERISTIC(BT_UUID_HIDS_CTRL_POINT,
			       BT_GATT_CHRC_WRITE_WITHOUT_RESP,
			       BT_GATT_PERM_WRITE, NULL, write_ctrl_point, NULL),
	BT_GATT_CHARACTERISTIC(BT_UUID_HIDS_PROTOCOL_MODE,
			       BT_GATT_CHRC_READ | BT_GATT_CHRC_WRITE_WITHOUT_RESP,
			       BT_GATT_PERM_READ | BT_GATT_PERM_WRITE,
			       read_protocol_mode, write_protocol_mode, NULL),

	/* Keyboard */
	BT_GATT_CHARACTERISTIC(BT_UUID_HIDS_REPORT,
			       BT_GATT_CHRC_READ | BT_GATT_CHRC_NOTIFY,
			       BT_GATT_PERM_READ,
			       read_report, NULL, NULL),
	BT_GATT_CCC(ccc_changed, BT_GATT_PERM_READ | BT_GATT_PERM_WRITE),
	BT_GATT_DESCRIPTOR(BT_UUID_HIDS_REPORT_REF, BT_GATT_PERM_READ,
			   read_report_ref, NULL, report_ref_keyboard),

	/* Mouse */
	BT_GATT_CHARACTERISTIC(BT_UUID_HIDS_REPORT,
			       BT_GATT_CHRC_READ | BT_GATT_CHRC_NOTIFY,
			       BT_GATT_PERM_READ,
			       read_report, NULL, NULL),
	BT_GATT_CCC(ccc_changed, BT_GATT_PERM_READ | BT_GATT_PERM_WRITE),
	BT_GATT_DESCRIPTOR(BT_UUID_HIDS_REPORT_REF, BT_GATT_PERM_READ,
			   read_report_ref, NULL, report_ref_mouse),

	/* Consumer control */
	BT_GATT_CHARACTERISTIC(BT_UUID_HIDS_REPORT,
			       BT_GATT_CHRC_READ | BT_GATT_CHRC_NOTIFY,
			       BT_GATT_PERM_READ,
			       read_report, NULL, NULL),
	BT_GATT_CCC(ccc_changed, BT_GATT_PERM_READ | BT_GATT_PERM_WRITE),
	BT_GATT_DESCRIPTOR(BT_UUID_HIDS_REPORT_REF, BT_GATT_PERM_READ,
			   read_report_ref, NULL, report_ref_consumer),
);

static const struct bt_data ad[] = {
	BT_DATA_BYTES(BT_DATA_FLAGS, (BT_LE_AD_GENERAL | BT_LE_AD_NO_BREDR)),
	BT_DATA_BYTES(BT_DATA_UUID16_ALL,
		      BT_UUID_16_ENCODE(BT_UUID_HIDS_VAL)),
	BT_DATA(BT_DATA_NAME_COMPLETE, CONFIG_BT_DEVICE_NAME,
		sizeof(CONFIG_BT_DEVICE_NAME) - 1),
};

static const struct bt_data sd[] = {
	BT_DATA_BYTES(BT_DATA_UUID16_ALL,
		      BT_UUID_16_ENCODE(BT_UUID_HIDS_VAL)),
};

static bool all_slots_connected(void)
{
	for (int i = 0; i < PTT_HOST_COUNT; i++) {
		if (conns[i] == NULL) {
			return false;
		}
	}

	return true;
}

static bool any_conn(void)
{
	for (int i = 0; i < PTT_HOST_COUNT; i++) {
		if (conns[i] != NULL) {
			return true;
		}
	}

	return false;
}

static bool have_peers(void)
{
	for (int i = 0; i < PTT_HOST_COUNT; i++) {
		bt_addr_le_t peer;

		if (hosts_peer((uint8_t)i, &peer)) {
			return true;
		}
	}

	return false;
}

static int start_advertising(void)
{
	return bt_le_adv_start(BT_LE_ADV_CONN_FAST_1, ad, ARRAY_SIZE(ad),
			       sd, ARRAY_SIZE(sd));
}

static void adv_work_handler(struct k_work *work);

static K_WORK_DELAYABLE_DEFINE(adv_work, adv_work_handler);

static void adv_work_handler(struct k_work *work)
{
	ARG_UNUSED(work);

	(void)bt_le_adv_stop();

	{
		int err = start_advertising();

		atomic_set(&adv_err, (err == -EALREADY) ? 0 : err);
	}

	/* Watchdog: recover if the controller ever stops advertising. */
	k_work_reschedule(&adv_work, K_SECONDS(5));
}

void ble_refresh(void)
{
	k_work_reschedule(&adv_work, K_MSEC(100));
}

void ble_unpair_all(void)
{
	(void)bt_unpair(BT_ID_DEFAULT, NULL);
}

void ble_unpair_peer(const bt_addr_le_t *addr)
{
	(void)bt_unpair(BT_ID_DEFAULT, addr);
}

void ble_disconnect_all(void)
{
	for (int i = 0; i < PTT_HOST_COUNT; i++) {
		if (conns[i] != NULL) {
			(void)bt_conn_disconnect(conns[i],
						 BT_HCI_ERR_REMOTE_USER_TERM_CONN);
		}
	}
}

void ble_disconnect_slot(uint8_t slot)
{
	if (slot < PTT_HOST_COUNT && conns[slot] != NULL) {
		(void)bt_conn_disconnect(conns[slot],
					 BT_HCI_ERR_REMOTE_USER_TERM_CONN);
	}
}

int ble_new_identity(void)
{
	ble_disconnect_all();
	(void)bt_unpair(BT_ID_DEFAULT, NULL);
	(void)settings_delete("bt/irk");
	return settings_delete("bt/id");
}

int ble_adv_start(void)
{
	return start_advertising();
}

int ble_last_security_error(void)
{
	return (int)atomic_get(&sec_err);
}

int ble_adv_error(void)
{
	return (int)atomic_get(&adv_err);
}

static void peer_identity(const bt_addr_le_t *addr, bt_addr_le_t *out)
{
	struct bt_keys *keys = bt_keys_find_irk(BT_ID_DEFAULT, addr);

	*out = (keys != NULL) ? keys->addr : *addr;
}

static void connected(struct bt_conn *conn, uint8_t err)
{
	const bt_addr_le_t *dst;
	bt_addr_le_t id;
	int slot;

	if (err) {
		return;
	}

	dst = bt_conn_get_dst(conn);
	peer_identity(dst, &id);
	slot = hosts_slot_for(&id);

	if (slot < 0) {
		if (!hosts_pairing_active()) {
			/* Outside pairing only bonded hosts of known slots may join. */
			(void)bt_conn_disconnect(conn,
						 BT_HCI_ERR_REMOTE_USER_TERM_CONN);
			return;
		}
		/*
		 * Pairing mode: this connection is a candidate for the active
		 * slot. The peer is stored only after security succeeds.
		 */
		slot = (int)hosts_active();
	}

	if (conns[slot] != NULL) {
		bt_conn_unref(conns[slot]);
	}
	conns[slot] = bt_conn_ref(conn);

	proto_event_conn(1, 0);

	if (bt_conn_get_security(conn) < BT_SECURITY_L2) {
		int sec_rc = bt_conn_set_security(conn, BT_SECURITY_L2);

		if (sec_rc != 0) {
			atomic_set(&sec_err, sec_rc);
		}
	}

	ble_refresh();
}

static void disconnected(struct bt_conn *conn, uint8_t reason)
{
	ARG_UNUSED(reason);

	for (int i = 0; i < PTT_HOST_COUNT; i++) {
		if (conns[i] == conn) {
			bt_conn_unref(conns[i]);
			conns[i] = NULL;
		}
	}

	proto_event_conn(0, reason);

	hosts_flush();
	ble_refresh();
}

static void security_changed(struct bt_conn *conn, bt_security_t level,
			     enum bt_security_err err)
{
	ARG_UNUSED(level);

	atomic_set(&sec_err, (int)err);

	/* The host may have forgotten the bond while ours is still stored. */
	if (err == BT_SECURITY_ERR_AUTH_FAIL ||
	    err == BT_SECURITY_ERR_PIN_OR_KEY_MISSING) {
		bt_addr_le_t id;

		peer_identity(bt_conn_get_dst(conn), &id);
		(void)bt_unpair(BT_ID_DEFAULT, &id);
		return;
	}

	if (err == BT_SECURITY_ERR_SUCCESS) {
		bt_addr_le_t id;

		/* Store the stable identity, not the resolvable private address. */
		peer_identity(bt_conn_get_dst(conn), &id);
		for (int i = 0; i < PTT_HOST_COUNT; i++) {
			if (conns[i] == conn) {
				hosts_assign((uint8_t)i, &id);
				if (i == (int)hosts_active()) {
					hosts_pairing_done();
				}
				break;
			}
		}
	}
}

BT_CONN_CB_DEFINE(conn_callbacks) = {
	.connected = connected,
	.disconnected = disconnected,
	.security_changed = security_changed,
};

static void auth_cancel(struct bt_conn *conn)
{
	ARG_UNUSED(conn);
}

static struct bt_conn_auth_cb auth_cb = {
	.cancel = auth_cancel,
};

bool ble_connected(void)
{
	return conns[hosts_active()] != NULL;
}

bool ble_slot_connected(uint8_t slot)
{
	return slot < PTT_HOST_COUNT && conns[slot] != NULL;
}

int ble_hid_report(uint8_t report_id, const uint8_t *data, size_t len)
{
	struct bt_conn *conn = conns[hosts_active()];
	const struct bt_gatt_attr *attr;

	if (conn == NULL) {
		return -ENOTCONN;
	}

	switch (report_id) {
	case HID_REPORT_ID_KEYBOARD:
		attr = ATTR_REPORT_KB;
		break;
	case HID_REPORT_ID_MOUSE:
		attr = ATTR_REPORT_MOUSE;
		break;
	case HID_REPORT_ID_CONSUMER:
		attr = ATTR_REPORT_CONSUMER;
		break;
	default:
		return -EINVAL;
	}

	if (!bt_gatt_is_subscribed(conn, attr, BT_GATT_CCC_NOTIFY)) {
		return -EAGAIN;
	}

	return bt_gatt_notify(conn, attr, data, len);
}

int ble_init(void)
{
	int err;

	err = bt_enable(NULL);
	if (err) {
		return err;
	}

	err = bt_conn_auth_cb_register(&auth_cb);
	if (err) {
		return err;
	}

	err = settings_load();
	if (err) {
		return err;
	}

	hosts_prune_unbonded();
	hosts_prune_bonds();

	err = start_advertising();
	atomic_set(&adv_err, err);
	k_work_reschedule(&adv_work, K_SECONDS(5));

	return err;
}
