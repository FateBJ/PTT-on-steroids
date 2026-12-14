/*
 * SPDX-License-Identifier: Apache-2.0
 */

#include "cfg.h"

#include <stdarg.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include <zephyr/sys/crc.h>
#include <zephyr/sys/util.h>

#define JSMN_PARENT_LINKS
#include "jsmn.h"

#define CFG_TOKENS 768

config_t g_cfg;

static jsmntok_t tokens[CFG_TOKENS];


static void action_none(action_t *a)
{
	memset(a, 0, sizeof(*a));
	a->type = ACTION_NONE;
}

void cfg_defaults(config_t *cfg)
{
	memset(cfg, 0, sizeof(*cfg));

	cfg->magic = CFG_MAGIC;
	cfg->version = CFG_VERSION;
	cfg->size = sizeof(*cfg);
	cfg->seq = 0;

	strncpy(cfg->name, "PTT Pedal", sizeof(cfg->name) - 1);
	cfg->debounce_ms = 8;
	cfg->brightness = 128;
	cfg->slot_count = CFG_MAX_SLOTS;
	cfg->max_hold_ms = 180000;
	cfg->sleep_after_s = 0;
	cfg->active_slot = 0;

	for (int i = 0; i < CFG_MAX_SLOTS; i++) {
		snprintf(cfg->slots[i].name, sizeof(cfg->slots[i].name), "PC %d", i + 1);
		cfg->slots[i].color = (uint8_t)(i + 1);
	}

	action_none(&cfg->press);
	cfg->press.type = ACTION_KEY;
	cfg->press.usage = 0x68; /* F13 */

	action_none(&cfg->release);
	cfg->macro_count = 0;
}

bool cfg_validate(const config_t *cfg, const char **err)
{
	if (memchr(cfg->name, '\0', sizeof(cfg->name)) == NULL) {
		*err = "name";
		return false;
	}
	if (cfg->debounce_ms < 2 || cfg->debounce_ms > 50) {
		*err = "debounce_ms";
		return false;
	}
	if (cfg->max_hold_ms > 3600000U) {
		*err = "max_hold_ms";
		return false;
	}
	if (cfg->slot_count < 1 || cfg->slot_count > CFG_MAX_SLOTS) {
		*err = "slot_count";
		return false;
	}
	if (cfg->active_slot >= cfg->slot_count) {
		*err = "slot";
		return false;
	}

	const action_t *actions[] = { &cfg->press, &cfg->release };

	for (size_t i = 0; i < ARRAY_SIZE(actions); i++) {
		const action_t *a = actions[i];

		switch (a->type) {
		case ACTION_NONE:
			break;
		case ACTION_KEY:
			if (a->usage == 0 && a->mods == 0) {
				*err = "key_empty";
				return false;
			}
			break;
		case ACTION_CONSUMER:
			if (a->param == 0) {
				*err = "consumer_usage";
				return false;
			}
			break;
		case ACTION_MOUSE:
			if (a->button < 1 || a->button > 5) {
				*err = "mouse_button";
				return false;
			}
			break;
		case ACTION_MACRO:
			if (a->param >= cfg->macro_count) {
				*err = "macro_id";
				return false;
			}
			break;
		default:
			*err = "action_type";
			return false;
		}
	}

	if (cfg->macro_count > CFG_MAX_MACROS) {
		*err = "macro_count";
		return false;
	}

	for (int i = 0; i < cfg->macro_count; i++) {
		const macro_t *m = &cfg->macros[i];

		if (m->step_count > CFG_MAX_STEPS) {
			*err = "macro_steps";
			return false;
		}

		for (int j = 0; j < m->step_count; j++) {
			const macro_step_t *st = &m->steps[j];
			int dx = (int16_t)st->param;
			int dy = (int16_t)st->param2;

			switch (st->op) {
			case MACRO_OP_KEY:
			case MACRO_OP_WHEEL:
			case MACRO_OP_DELAY:
				break;
			case MACRO_OP_MOUSE:
				if (st->usage < 1 || st->usage > 5) {
					*err = "macro_button";
					return false;
				}
				break;
			case MACRO_OP_MOVE:
				if (dx < -127 || dx > 127 || dy < -127 || dy > 127) {
					*err = "macro_move";
					return false;
				}
				break;
			default:
				*err = "macro_op";
				return false;
			}
		}
	}

	return true;
}

uint32_t cfg_crc(const config_t *cfg)
{
	config_t tmp = *cfg;

	tmp.crc = 0;

	return crc32_ieee((const uint8_t *)&tmp, sizeof(tmp));
}

static int append(char *buf, size_t len, int off, const char *fmt, ...)
{
	va_list ap;
	int n;

	if (off < 0 || (size_t)off >= len) {
		return -1;
	}

	va_start(ap, fmt);
	n = vsnprintf(buf + off, len - off, fmt, ap);
	va_end(ap);

	if (n < 0 || (size_t)off + (size_t)n >= len) {
		return -1;
	}

	return off + n;
}

static int action_to_json(const action_t *a, char *buf, size_t len, int off)
{
	switch (a->type) {
	case ACTION_KEY:
		return append(buf, len, off,
			      "{\"type\":\"key\",\"usage\":%u,\"mods\":%u}",
			      a->usage, a->mods);
	case ACTION_CONSUMER:
		return append(buf, len, off,
			      "{\"type\":\"consumer\",\"usage\":%u}", a->param);
	case ACTION_MOUSE:
		return append(buf, len, off,
			      "{\"type\":\"mouse\",\"button\":%u}", a->button);
	case ACTION_MACRO:
		return append(buf, len, off,
			      "{\"type\":\"macro\",\"id\":%u}", a->param);
	default:
		return append(buf, len, off, "{\"type\":\"none\"}");
	}
}

int cfg_to_json(const config_t *cfg, char *buf, size_t len)
{
	int off;

	off = append(buf, len, 0, "{\"schema\":%u,\"name\":\"%s\","
		     "\"debounce_ms\":%u,\"max_hold_ms\":%u,\"sleep_after_s\":%u,"
		     "\"brightness\":%u,\"slot\":%u,\"slots\":[",
		     CFG_VERSION, cfg->name, cfg->debounce_ms, cfg->max_hold_ms,
		     cfg->sleep_after_s, cfg->brightness, cfg->active_slot);
	if (off < 0) {
		return -1;
	}

	for (int i = 0; i < cfg->slot_count; i++) {
		off = append(buf, len, off, "%s{\"name\":\"%s\",\"color\":%u}",
			     i == 0 ? "" : ",", cfg->slots[i].name,
			     cfg->slots[i].color);
		if (off < 0) {
			return -1;
		}
	}

	off = append(buf, len, off, "],\"press\":");
	if (off < 0) {
		return -1;
	}
	off = action_to_json(&cfg->press, buf, len, off);
	if (off < 0) {
		return -1;
	}
	off = append(buf, len, off, ",\"release\":");
	if (off < 0) {
		return -1;
	}
	off = action_to_json(&cfg->release, buf, len, off);
	if (off < 0) {
		return -1;
	}

	off = append(buf, len, off, ",\"macros\":[");
	if (off < 0) {
		return -1;
	}

	for (int i = 0; i < cfg->macro_count; i++) {
		const macro_t *m = &cfg->macros[i];

		off = append(buf, len, off, "%s{\"steps\":[", i == 0 ? "" : ",");
		if (off < 0) {
			return -1;
		}

		for (int j = 0; j < m->step_count; j++) {
			const macro_step_t *st = &m->steps[j];
			int dx = (int16_t)st->param;
			int dy = (int16_t)st->param2;

			switch (st->op) {
			case MACRO_OP_KEY:
				off = append(buf, len, off,
					     "%s{\"op\":\"key\",\"down\":%u,"
					     "\"usage\":%u,\"mods\":%u}",
					     j == 0 ? "" : ",", st->flags & 1U,
					     st->usage, st->mods);
				break;
			case MACRO_OP_MOUSE:
				off = append(buf, len, off,
					     "%s{\"op\":\"mouse\",\"down\":%u,"
					     "\"button\":%u}",
					     j == 0 ? "" : ",", st->flags & 1U,
					     st->usage);
				break;
			case MACRO_OP_MOVE:
				off = append(buf, len, off,
					     "%s{\"op\":\"move\",\"dx\":%d,"
					     "\"dy\":%d}",
					     j == 0 ? "" : ",", dx, dy);
				break;
			case MACRO_OP_WHEEL:
				off = append(buf, len, off,
					     "%s{\"op\":\"wheel\",\"delta\":%d}",
					     j == 0 ? "" : ",", dx);
				break;
			case MACRO_OP_DELAY:
				off = append(buf, len, off,
					     "%s{\"op\":\"delay\",\"ms\":%u}",
					     j == 0 ? "" : ",", st->param);
				break;
			default:
				return -1;
			}

			if (off < 0) {
				return -1;
			}
		}

		off = append(buf, len, off, "]}");
		if (off < 0) {
			return -1;
		}
	}

	off = append(buf, len, off, "]");
	if (off < 0) {
		return -1;
	}

	return append(buf, len, off, "}");
}

static bool tok_eq(const char *js, const jsmntok_t *t, const char *s)
{
	size_t n = (size_t)(t->end - t->start);

	return strlen(s) == n && strncmp(js + t->start, s, n) == 0;
}

/* Index of the value token for an object key, or -1. */
static int find_key(const char *js, const jsmntok_t *t, int count, int obj,
		    const char *key)
{
	if (obj < 0 || obj >= count || t[obj].type != JSMN_OBJECT) {
		return -1;
	}

	for (int i = obj + 1; i < count; i++) {
		if (t[i].parent != obj) {
			continue;
		}
		if (t[i].type == JSMN_STRING && tok_eq(js, &t[i], key)) {
			return i + 1;
		}
	}

	return -1;
}

static bool tok_int(const char *js, const jsmntok_t *t, int idx, int *out)
{
	char tmp[16];
	int n;
	char *end;
	long v;

	if (idx < 0 || t[idx].type != JSMN_PRIMITIVE) {
		return false;
	}

	n = t[idx].end - t[idx].start;
	if (n <= 0 || (size_t)n >= sizeof(tmp)) {
		return false;
	}

	memcpy(tmp, js + t[idx].start, (size_t)n);
	tmp[n] = '\0';

	v = strtol(tmp, &end, 10);
	if (*end != '\0' || v < -1000000L || v > 1000000L) {
		return false;
	}

	*out = (int)v;

	return true;
}

static bool tok_bool(const char *js, const jsmntok_t *t, int idx, int *out)
{
	char tmp[8];
	int n;

	if (idx < 0 || t[idx].type != JSMN_PRIMITIVE) {
		return false;
	}

	n = t[idx].end - t[idx].start;
	if (n <= 0 || (size_t)n >= sizeof(tmp)) {
		return false;
	}

	memcpy(tmp, js + t[idx].start, (size_t)n);
	tmp[n] = '\0';

	if (strcmp(tmp, "true") == 0) {
		*out = 1;
		return true;
	}
	if (strcmp(tmp, "false") == 0) {
		*out = 0;
		return true;
	}

	char *end;
	long v = strtol(tmp, &end, 10);

	if (*end != '\0') {
		return false;
	}

	*out = (int)v;

	return true;
}

static bool tok_str(const char *js, const jsmntok_t *t, int idx, char *out,
		    size_t len)
{
	int n;

	if (idx < 0 || t[idx].type != JSMN_STRING) {
		return false;
	}

	n = t[idx].end - t[idx].start;
	if (n < 0 || (size_t)n >= len) {
		return false;
	}

	memcpy(out, js + t[idx].start, (size_t)n);
	out[n] = '\0';

	return true;
}

static bool parse_step(const char *js, const jsmntok_t *t, int count, int idx,
		       macro_step_t *st, const char **err)
{
	char op[12];
	int v;
	int dx;
	int dy;

	memset(st, 0, sizeof(*st));

	if (!tok_str(js, t, find_key(js, t, count, idx, "op"), op, sizeof(op))) {
		*err = "macro_op";
		return false;
	}

	if (strcmp(op, "key") == 0) {
		st->op = MACRO_OP_KEY;
		if (!tok_bool(js, t, find_key(js, t, count, idx, "down"), &v)) {
			*err = "macro_down";
			return false;
		}
		st->flags = v ? 1U : 0U;
		if (!tok_int(js, t, find_key(js, t, count, idx, "usage"), &v) ||
		    v < 0 || v > 255) {
			*err = "macro_usage";
			return false;
		}
		st->usage = (uint8_t)v;
		if (find_key(js, t, count, idx, "mods") >= 0) {
			if (!tok_int(js, t, find_key(js, t, count, idx, "mods"), &v) ||
			    v < 0 || v > 255) {
				*err = "macro_mods";
				return false;
			}
			st->mods = (uint8_t)v;
		}
		return true;
	}

	if (strcmp(op, "mouse") == 0) {
		st->op = MACRO_OP_MOUSE;
		if (!tok_bool(js, t, find_key(js, t, count, idx, "down"), &v)) {
			*err = "macro_down";
			return false;
		}
		st->flags = v ? 1U : 0U;
		if (!tok_int(js, t, find_key(js, t, count, idx, "button"), &v) ||
		    v < 1 || v > 5) {
			*err = "macro_button";
			return false;
		}
		st->usage = (uint8_t)v;
		return true;
	}

	if (strcmp(op, "move") == 0) {
		st->op = MACRO_OP_MOVE;
		dx = 0;
		dy = 0;
		if (find_key(js, t, count, idx, "dx") >= 0 &&
		    !tok_int(js, t, find_key(js, t, count, idx, "dx"), &dx)) {
			*err = "macro_move";
			return false;
		}
		if (find_key(js, t, count, idx, "dy") >= 0 &&
		    !tok_int(js, t, find_key(js, t, count, idx, "dy"), &dy)) {
			*err = "macro_move";
			return false;
		}
		if (dx < -127 || dx > 127 || dy < -127 || dy > 127) {
			*err = "macro_move";
			return false;
		}
		st->param = (uint16_t)(int16_t)dx;
		st->param2 = (uint16_t)(int16_t)dy;
		return true;
	}

	if (strcmp(op, "wheel") == 0) {
		st->op = MACRO_OP_WHEEL;
		if (!tok_int(js, t, find_key(js, t, count, idx, "delta"), &v) ||
		    v < -127 || v > 127) {
			*err = "macro_wheel";
			return false;
		}
		st->param = (uint16_t)(int16_t)v;
		return true;
	}

	if (strcmp(op, "delay") == 0) {
		st->op = MACRO_OP_DELAY;
		if (!tok_int(js, t, find_key(js, t, count, idx, "ms"), &v) ||
		    v < 0 || v > 60000) {
			*err = "macro_delay";
			return false;
		}
		st->param = (uint16_t)v;
		return true;
	}

	*err = "macro_op";
	return false;
}

static bool parse_action(const char *js, const jsmntok_t *t, int count, int idx,
			 action_t *a, const char **err)
{
	char type[16];
	int v;

	action_none(a);

	if (idx < 0 || t[idx].type != JSMN_OBJECT) {
		*err = "action_object";
		return false;
	}

	if (!tok_str(js, t, find_key(js, t, count, idx, "type"), type, sizeof(type))) {
		*err = "action_type";
		return false;
	}

	if (strcmp(type, "none") == 0) {
		a->type = ACTION_NONE;
		return true;
	}

	if (strcmp(type, "key") == 0) {
		a->type = ACTION_KEY;
		if (find_key(js, t, count, idx, "usage") >= 0) {
			if (!tok_int(js, t, find_key(js, t, count, idx, "usage"), &v) ||
			    v < 0 || v > 255) {
				*err = "key_usage";
				return false;
			}
			a->usage = (uint8_t)v;
		}
		if (find_key(js, t, count, idx, "mods") >= 0) {
			if (!tok_int(js, t, find_key(js, t, count, idx, "mods"), &v) ||
			    v < 0 || v > 255) {
				*err = "key_mods";
				return false;
			}
			a->mods = (uint8_t)v;
		}
		return true;
	}

	if (strcmp(type, "consumer") == 0) {
		a->type = ACTION_CONSUMER;
		if (!tok_int(js, t, find_key(js, t, count, idx, "usage"), &v) ||
		    v < 1 || v > 0x3FF) {
			*err = "consumer_usage";
			return false;
		}
		a->param = (uint16_t)v;
		return true;
	}

	if (strcmp(type, "mouse") == 0) {
		a->type = ACTION_MOUSE;
		if (!tok_int(js, t, find_key(js, t, count, idx, "button"), &v) ||
		    v < 1 || v > 5) {
			*err = "mouse_button";
			return false;
		}
		a->button = (uint8_t)v;
		return true;
	}

	if (strcmp(type, "macro") == 0) {
		a->type = ACTION_MACRO;
		if (!tok_int(js, t, find_key(js, t, count, idx, "id"), &v) ||
		    v < 0 || v >= CFG_MAX_MACROS) {
			*err = "macro_id";
			return false;
		}
		a->param = (uint16_t)v;
		return true;
	}

	*err = "action_type";
	return false;
}

bool cfg_from_json(const char *json, config_t *cfg, const char **err)
{
	jsmn_parser p;
	jsmntok_t *t;
	int count;
	int idx;
	int v;

	t = tokens;

	jsmn_init(&p);
	count = jsmn_parse(&p, json, strlen(json), t, CFG_TOKENS);
	if (count < 1 || t[0].type != JSMN_OBJECT) {
		*err = "bad_json";
		return false;
	}

	cfg_defaults(cfg);

	idx = find_key(json, t, count, 0, "schema");
	if (idx >= 0) {
		if (!tok_int(json, t, idx, &v) || v != (int)CFG_VERSION) {
			*err = "schema";
			return false;
		}
	}

	idx = find_key(json, t, count, 0, "name");
	if (idx >= 0 && !tok_str(json, t, idx, cfg->name, sizeof(cfg->name))) {
		*err = "name";
		return false;
	}

	idx = find_key(json, t, count, 0, "debounce_ms");
	if (idx >= 0) {
		if (!tok_int(json, t, idx, &v)) {
			*err = "debounce_ms";
			return false;
		}
		cfg->debounce_ms = (uint16_t)v;
	}

	idx = find_key(json, t, count, 0, "max_hold_ms");
	if (idx >= 0) {
		if (!tok_int(json, t, idx, &v) || v < 0) {
			*err = "max_hold_ms";
			return false;
		}
		cfg->max_hold_ms = (uint32_t)v;
	}

	idx = find_key(json, t, count, 0, "sleep_after_s");
	if (idx >= 0) {
		if (!tok_int(json, t, idx, &v) || v < 0) {
			*err = "sleep_after_s";
			return false;
		}
		cfg->sleep_after_s = (uint32_t)v;
	}

	idx = find_key(json, t, count, 0, "brightness");
	if (idx >= 0) {
		if (!tok_int(json, t, idx, &v) || v < 0 || v > 255) {
			*err = "brightness";
			return false;
		}
		cfg->brightness = (uint8_t)v;
	}

	idx = find_key(json, t, count, 0, "slot");
	if (idx >= 0) {
		if (!tok_int(json, t, idx, &v) || v < 0 || v >= CFG_MAX_SLOTS) {
			*err = "slot";
			return false;
		}
		cfg->active_slot = (uint8_t)v;
	}

	idx = find_key(json, t, count, 0, "slots");
	if (idx >= 0) {
		if (t[idx].type != JSMN_ARRAY || t[idx].size < 1 ||
		    t[idx].size > CFG_MAX_SLOTS) {
			*err = "slots";
			return false;
		}
		int elem = 0;

		cfg->slot_count = (uint8_t)t[idx].size;
		for (int i = idx + 1; i < count && elem < cfg->slot_count; i++) {
			int name_idx;
			int color_idx;

			if (t[i].parent != idx) {
				continue;
			}

			name_idx = find_key(json, t, count, i, "name");
			color_idx = find_key(json, t, count, i, "color");

			if (!tok_str(json, t, name_idx, cfg->slots[elem].name,
				     sizeof(cfg->slots[elem].name))) {
				*err = "slot_name";
				return false;
			}
			if (!tok_int(json, t, color_idx, &v) || v < 0 || v > 255) {
				*err = "slot_color";
				return false;
			}
			cfg->slots[elem].color = (uint8_t)v;
			elem++;
		}
	}

	idx = find_key(json, t, count, 0, "press");
	if (idx >= 0 && !parse_action(json, t, count, idx, &cfg->press, err)) {
		return false;
	}

	idx = find_key(json, t, count, 0, "release");
	if (idx >= 0 && !parse_action(json, t, count, idx, &cfg->release, err)) {
		return false;
	}

	idx = find_key(json, t, count, 0, "macros");
	if (idx >= 0) {
		int mi = 0;

		if (t[idx].type != JSMN_ARRAY || t[idx].size > CFG_MAX_MACROS) {
			*err = "macros";
			return false;
		}

		cfg->macro_count = (uint8_t)t[idx].size;

		for (int i = idx + 1; i < count && mi < cfg->macro_count; i++) {
			int steps;
			int si = 0;

			if (t[i].parent != idx) {
				continue;
			}

			steps = find_key(json, t, count, i, "steps");
			if (steps < 0 || t[steps].type != JSMN_ARRAY ||
			    t[steps].size > CFG_MAX_STEPS) {
				*err = "macro_steps";
				return false;
			}

			cfg->macros[mi].step_count = (uint8_t)t[steps].size;

			for (int j = steps + 1;
			     j < count && si < cfg->macros[mi].step_count; j++) {
				if (t[j].parent != steps) {
					continue;
				}
				if (!parse_step(json, t, count, j,
						&cfg->macros[mi].steps[si], err)) {
					return false;
				}
				si++;
			}

			mi++;
		}
	}

	return cfg_validate(cfg, err);
}
