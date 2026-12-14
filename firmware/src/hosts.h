/*
 * SPDX-License-Identifier: Apache-2.0
 */

#ifndef PTT_HOSTS_H_
#define PTT_HOSTS_H_

#include <stdbool.h>
#include <stdint.h>

#include <zephyr/bluetooth/addr.h>

#define PTT_HOSTS_MAGIC 0x50485354U /* "PHST" */
#define PTT_HOST_COUNT  3

typedef struct {
	uint32_t magic;
	uint32_t crc;
	uint8_t active;
	uint8_t valid[PTT_HOST_COUNT];
	uint8_t peers[PTT_HOST_COUNT][sizeof(bt_addr_le_t)];
} hosts_store_t;

int hosts_init(void);
uint8_t hosts_active(void);
bool hosts_peer(uint8_t slot, bt_addr_le_t *addr);
void hosts_select(uint8_t slot);
void hosts_next(void);
void hosts_pair(uint8_t slot);
void hosts_clear(uint8_t slot);
void hosts_set_peer(const bt_addr_le_t *addr);
void hosts_flush(void);

#endif /* PTT_HOSTS_H_ */
