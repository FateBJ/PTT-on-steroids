/*
 * SPDX-License-Identifier: Apache-2.0
 */

#include "actions.h"

#include <zephyr/kernel.h>
#include <zephyr/sys/util.h>

#include "hid.h"
#include "macro.h"

static const action_t *held;

static void apply(const action_t *a, bool down)
{
	switch (a->type) {
	case ACTION_KEY:
		if (down) {
			(void)hid_keyboard(a->mods, a->usage);
		} else {
			(void)hid_keyboard(0, 0);
		}
		break;
	case ACTION_CONSUMER:
		(void)hid_consumer(down ? a->param : 0);
		break;
	case ACTION_MOUSE:
		(void)hid_mouse(down ? BIT(a->button - 1) : 0, 0, 0, 0);
		break;
	case ACTION_MACRO:
		if (down) {
			macro_start(&g_cfg.macros[a->param]);
		}
		/*
		 * Do not stop the macro when the pedal is released: a press
		 * starts it and the macro runs to the end, including delays.
		 */
		break;
	default:
		break;
	}
}

void actions_press(const action_t *a)
{
	held = a;
	apply(a, true);
}

void actions_release(const action_t *release_action)
{
	if (held != NULL) {
		apply(held, false);
		held = NULL;
	}

	actions_tap(release_action);
}

void actions_tap(const action_t *a)
{
	if (a == NULL || a->type == ACTION_NONE) {
		return;
	}

	if (a->type == ACTION_MACRO) {
		macro_start(&g_cfg.macros[a->param]);
		return;
	}

	apply(a, true);
	k_msleep(30);
	apply(a, false);
}
