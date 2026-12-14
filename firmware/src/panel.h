/*
 * SPDX-License-Identifier: Apache-2.0
 */

#ifndef PTT_PANEL_H_
#define PTT_PANEL_H_

#include <stdbool.h>

bool panel_button_pressed(void);

/* The host button and slot LEDs are driven by a thread defined in panel.c. */

#endif /* PTT_PANEL_H_ */
