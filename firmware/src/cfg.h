/*
 * SPDX-License-Identifier: Apache-2.0
 */

#ifndef PTT_CFG_H_
#define PTT_CFG_H_

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#define CFG_MAGIC   0x5045444CU /* "PEDL" */
#define CFG_VERSION 1U
#define CFG_MAX_SLOTS 3
#define CFG_MAX_MACROS 4
#define CFG_MAX_STEPS  16

enum action_type {
	ACTION_NONE = 0,
	ACTION_KEY = 1,
	ACTION_CONSUMER = 2,
	ACTION_MOUSE = 3,
	ACTION_MACRO = 4,
};

enum macro_op {
	MACRO_OP_KEY = 1,
	MACRO_OP_MOUSE = 2,
	MACRO_OP_MOVE = 3,
	MACRO_OP_WHEEL = 4,
	MACRO_OP_DELAY = 5,
};

typedef struct {
	uint8_t op;
	uint8_t flags;   /* bit 0: key/mouse down */
	uint8_t usage;   /* key usage or mouse button */
	uint8_t mods;
	uint16_t param;  /* delay ms, dx, wheel delta */
	uint16_t param2; /* dy */
} macro_step_t;

typedef struct {
	uint8_t step_count;
	uint8_t reserved[3];
	macro_step_t steps[CFG_MAX_STEPS];
} macro_t;

typedef struct {
	uint8_t type;
	uint8_t flags;   /* bit 0: toggle (reserved) */
	uint8_t mods;
	uint8_t usage;   /* keyboard usage */
	uint8_t button;  /* mouse button 1..5 */
	uint8_t reserved;
	uint16_t param;  /* consumer usage */
} action_t;

typedef struct {
	char name[12];
	uint8_t color;
	uint8_t reserved[3];
} slot_t;

typedef struct {
	uint32_t magic;
	uint16_t version;
	uint16_t size;
	uint32_t seq;
	uint32_t crc;

	char name[24];
	uint16_t debounce_ms;
	uint8_t brightness;
	uint8_t slot_count;
	uint32_t max_hold_ms;
	uint32_t sleep_after_s;
	uint8_t active_slot;
	uint8_t reserved[3];

	slot_t slots[CFG_MAX_SLOTS];
	action_t press;
	action_t release;
	uint8_t macro_count;
	uint8_t reserved2[3];
	macro_t macros[CFG_MAX_MACROS];
} config_t;

extern config_t g_cfg;

void cfg_defaults(config_t *cfg);
bool cfg_validate(const config_t *cfg, const char **err);
uint32_t cfg_crc(const config_t *cfg);

int cfg_to_json(const config_t *cfg, char *buf, size_t len);
bool cfg_from_json(const char *json, config_t *cfg, const char **err);

#endif /* PTT_CFG_H_ */
