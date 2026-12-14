/*
 * SPDX-License-Identifier: Apache-2.0
 */

#ifndef PTT_PEDAL_H_
#define PTT_PEDAL_H_

#include <stdbool.h>

int pedal_init(void);
bool pedal_is_pressed(void);

/* Release the pedal thread once the configuration has been loaded. */
void pedal_start(void);

#endif /* PTT_PEDAL_H_ */
