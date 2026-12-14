/*
 * SPDX-License-Identifier: Apache-2.0
 */

#ifndef PTT_ACTIONS_H_
#define PTT_ACTIONS_H_

#include <stdbool.h>

#include "cfg.h"

void actions_press(const action_t *a);
void actions_release(const action_t *release_action);
void actions_tap(const action_t *a);

#endif /* PTT_ACTIONS_H_ */
