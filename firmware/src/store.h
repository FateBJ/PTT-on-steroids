/*
 * SPDX-License-Identifier: Apache-2.0
 */

#ifndef PTT_STORE_H_
#define PTT_STORE_H_

#include <stdint.h>

#include "cfg.h"

int store_init(void);
int store_load(config_t *cfg);
int store_save(config_t *cfg);

#endif /* PTT_STORE_H_ */
