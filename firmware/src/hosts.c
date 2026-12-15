/*
 * SPDX-License-Identifier: Apache-2.0
 */

#include "hosts.h"

#include <string.h>

#include <zephyr/kernel.h>
#include <zephyr/sys/crc.h>
#include <zephyr/bluetooth/bluetooth.h>

#include <host/keys.h>

#include "ble.h"
#include "cfg.h"
#include "store.h"

static hosts_store_t state;
static bool pending;
static bool pairing;

static uint32_t state_crc(const hosts_store_t *s);

static void save_now(void)
{
	state.magic = PTT_HOSTS_MAGIC;
	state.crc = 0;
	state.crc = state_crc(&state);

	(void)store_save_hosts(&state, sizeof(state));
	pending = false;
}

static void save_work_handler(struct k_work *work)
{
	ARG_UNUSED(work);

	if (pending) {
		save_now();
	}
}

static K_WORK_DELAYABLE_DEFINE(save_work, save_work_handler);

static void schedule_save(k_timeout_t delay)
{
	pending = true;
	k_work_reschedule(&save_work, delay);
}

void hosts_flush(void)
{
	if (pending) {
		(void)k_work_cancel_delayable(&save_work);
		save_now();
	}
}

static uint32_t state_crc(const hosts_store_t *s)
{
	hosts_store_t tmp = *s;

	tmp.crc = 0;

	return crc32_ieee((const uint8_t *)&tmp, sizeof(tmp));
}

int hosts_init(void)
{
	if (store_load_hosts(&state, sizeof(state)) != 0 ||
	    state.magic != PTT_HOSTS_MAGIC || state.crc != state_crc(&state) ||
	    state.active >= PTT_HOST_COUNT) {
		memset(&state, 0, sizeof(state));
		state.magic = PTT_HOSTS_MAGIC;
		state.crc = state_crc(&state);
	}

	g_cfg.active_slot = state.active;
	pairing = !state.valid[state.active];

	return 0;
}

uint8_t hosts_active(void)
{
	return state.active < PTT_HOST_COUNT ? state.active : 0;
}

bool hosts_peer(uint8_t slot, bt_addr_le_t *addr)
{
	if (slot >= PTT_HOST_COUNT || !state.valid[slot]) {
		return false;
	}

	memcpy(addr, state.peers[slot], sizeof(bt_addr_le_t));

	return true;
}

bool hosts_peer_valid(uint8_t slot)
{
	return slot < PTT_HOST_COUNT && state.valid[slot];
}

int hosts_slot_for(const bt_addr_le_t *addr)
{
	for (int i = 0; i < PTT_HOST_COUNT; i++) {
		if (state.valid[i] &&
		    memcmp(state.peers[i], addr, sizeof(bt_addr_le_t)) == 0) {
			return i;
		}
	}

	return -1;
}

int hosts_first_empty(void)
{
	for (int i = 0; i < PTT_HOST_COUNT; i++) {
		if (!state.valid[i]) {
			return i;
		}
	}

	return -1;
}

void hosts_assign(uint8_t slot, const bt_addr_le_t *addr)
{
	if (slot >= PTT_HOST_COUNT) {
		return;
	}

	memcpy(state.peers[slot], addr, sizeof(bt_addr_le_t));
	state.valid[slot] = 1;
	schedule_save(K_SECONDS(5));
}

void hosts_select(uint8_t slot)
{
	if (slot >= PTT_HOST_COUNT) {
		return;
	}

	state.active = slot;
	g_cfg.active_slot = slot;
	/* Selecting an empty slot is the same as entering pairing mode. */
	pairing = !state.valid[slot];
	schedule_save(K_MSEC(200));

	ble_refresh();
}

void hosts_next(void)
{
	hosts_select((uint8_t)((hosts_active() + 1U) % PTT_HOST_COUNT));
}

void hosts_drop_peer(uint8_t slot)
{
	if (slot >= PTT_HOST_COUNT) {
		return;
	}

	state.valid[slot] = 0;
	memset(state.peers[slot], 0, sizeof(state.peers[slot]));
	schedule_save(K_SECONDS(5));
}

void hosts_clear(uint8_t slot)
{
	if (slot >= PTT_HOST_COUNT) {
		return;
	}

	{
		bt_addr_le_t peer;

		if (hosts_peer(slot, &peer)) {
			ble_unpair_peer(&peer);
		}
	}

	state.valid[slot] = 0;
	memset(state.peers[slot], 0, sizeof(state.peers[slot]));
	schedule_save(K_MSEC(200));
}

void hosts_pair(uint8_t slot)
{
	if (slot >= PTT_HOST_COUNT) {
		return;
	}

	ble_disconnect_slot(slot);
	hosts_clear(slot);
	hosts_select(slot);
	pairing = true;
	ble_refresh();
}

static bt_addr_le_t stale_bonds[CONFIG_BT_MAX_PAIRED];
static size_t stale_count;

static void collect_stale_bond(struct bt_keys *keys, void *data)
{
	ARG_UNUSED(data);

	for (int i = 0; i < PTT_HOST_COUNT; i++) {
		bt_addr_le_t peer;

		if (hosts_peer((uint8_t)i, &peer) &&
		    bt_addr_le_eq(&keys->addr, &peer)) {
			return;
		}
	}

	if (stale_count < ARRAY_SIZE(stale_bonds)) {
		stale_bonds[stale_count++] = keys->addr;
	}
}

void hosts_prune_bonds(void)
{
	stale_count = 0;
	bt_keys_foreach_type(BT_KEYS_ALL, collect_stale_bond, NULL);

	for (size_t i = 0; i < stale_count; i++) {
		(void)bt_unpair(BT_ID_DEFAULT, &stale_bonds[i]);
	}
}

void hosts_prune_unbonded(void)
{
	for (int i = 0; i < PTT_HOST_COUNT; i++) {
		bt_addr_le_t peer;

		if (!hosts_peer_valid((uint8_t)i) ||
		    !hosts_peer((uint8_t)i, &peer)) {
			continue;
		}

		if (bt_keys_find_addr(BT_ID_DEFAULT, &peer) == NULL) {
			state.valid[i] = 0;
			memset(state.peers[i], 0, sizeof(state.peers[i]));
		}
	}

	pairing = !state.valid[state.active];
	schedule_save(K_SECONDS(5));
}

void hosts_pairing_done(void)
{
	pairing = false;
}

bool hosts_pairing_active(void)
{
	return pairing;
}
