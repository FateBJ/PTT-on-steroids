/*
 * SPDX-License-Identifier: Apache-2.0
 */

#ifndef PTT_BLE_H_
#define PTT_BLE_H_

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#include <zephyr/bluetooth/addr.h>

int ble_init(void);
int ble_adv_start(void);
int ble_new_identity(void);
int ble_adv_error(void);
int ble_last_security_error(void);
void ble_refresh(void);
void ble_disconnect_slot(uint8_t slot);
void ble_disconnect_all(void);
void ble_unpair_all(void);
void ble_unpair_peer(const bt_addr_le_t *addr);
bool ble_connected(void);
bool ble_slot_connected(uint8_t slot);

/* Send an input report over HOGP; data does not include the report ID. */
int ble_hid_report(uint8_t report_id, const uint8_t *data, size_t len);

#endif /* PTT_BLE_H_ */
