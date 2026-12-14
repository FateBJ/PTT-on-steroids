/*
 * SPDX-License-Identifier: Apache-2.0
 *
 * Non-blocking macro player: takes over keyboard, mouse and consumer reports
 * and releases everything when it finishes or is stopped.
 */

#include "macro.h"

#include <zephyr/kernel.h>
#include <zephyr/sys/atomic.h>
#include <zephyr/sys/util.h>

#include "hid.h"

static K_SEM_DEFINE(start_sem, 0, 1);
static const macro_t *pending;
static atomic_t running;

static uint8_t held_keys[6];
static uint8_t held_mods;
static uint8_t mouse_mask;

static void send_keys(void)
{
	(void)hid_keyboard_state(held_mods, held_keys);
}

static void key_down(uint8_t usage, uint8_t mods)
{
	if (usage != 0) {
		for (int i = 0; i < 6; i++) {
			if (held_keys[i] == 0) {
				held_keys[i] = usage;
				break;
			}
		}
	}

	held_mods |= mods;
	send_keys();
}

static void key_up(uint8_t usage)
{
	bool any = false;

	for (int i = 0; i < 6; i++) {
		if (held_keys[i] == usage) {
			held_keys[i] = 0;
		}
		if (held_keys[i] != 0) {
			any = true;
		}
	}

	if (!any) {
		held_mods = 0;
	}

	send_keys();
}

static void release_all(void)
{
	for (int i = 0; i < 6; i++) {
		held_keys[i] = 0;
	}
	held_mods = 0;
	mouse_mask = 0;

	(void)hid_keyboard(0, 0);
	(void)hid_mouse(0, 0, 0, 0);
	(void)hid_consumer(0);
}

static void macro_thread(void *a, void *b, void *c)
{
	ARG_UNUSED(a);
	ARG_UNUSED(b);
	ARG_UNUSED(c);

	while (true) {
		k_sem_take(&start_sem, K_FOREVER);

		const macro_t *m = pending;

		for (int i = 0; i < m->step_count && atomic_get(&running); i++) {
			const macro_step_t *st = &m->steps[i];

			switch (st->op) {
			case MACRO_OP_KEY:
				if (st->flags & 1U) {
					key_down(st->usage, st->mods);
				} else {
					key_up(st->usage);
				}
				break;
			case MACRO_OP_MOUSE:
				if (st->flags & 1U) {
					mouse_mask |= BIT(st->usage - 1U);
				} else {
					mouse_mask &= ~BIT(st->usage - 1U);
				}
				(void)hid_mouse(mouse_mask, 0, 0, 0);
				break;
			case MACRO_OP_MOVE:
				(void)hid_mouse(0, (int8_t)st->param,
						(int8_t)st->param2, 0);
				break;
			case MACRO_OP_WHEEL:
				(void)hid_mouse(0, 0, 0, (int8_t)st->param);
				break;
			case MACRO_OP_DELAY:
				for (uint32_t left = st->param;
				     left > 0 && atomic_get(&running);
				     left -= MIN(left, 50U)) {
					k_msleep(MIN(left, 50U));
				}
				break;
			default:
				break;
			}
		}

		atomic_set(&running, 0);
		release_all();
	}
}

K_THREAD_DEFINE(macro_thread_id, 2048, macro_thread, NULL, NULL, NULL, 9, 0, 0);

void macro_start(const macro_t *m)
{
	if (m == NULL || m->step_count == 0 || atomic_get(&running)) {
		return;
	}

	pending = m;
	atomic_set(&running, 1);
	k_sem_give(&start_sem);
}

void macro_stop(void)
{
	atomic_set(&running, 0);
}

bool macro_running(void)
{
	return atomic_get(&running) != 0;
}
