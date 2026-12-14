/*
 * SPDX-License-Identifier: Apache-2.0
 */

#ifndef PTT_MACRO_H_
#define PTT_MACRO_H_

#include <stdbool.h>

#include "cfg.h"

void macro_start(const macro_t *m);
void macro_stop(void);
bool macro_running(void);

#endif /* PTT_MACRO_H_ */
