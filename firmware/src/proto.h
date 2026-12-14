/*
 * SPDX-License-Identifier: Apache-2.0
 */

#ifndef PTT_PROTO_H_
#define PTT_PROTO_H_

#include <stdbool.h>

int proto_init(void);
void proto_event_pedal(bool pressed);
void proto_set_dtr(bool on);
void proto_set_hid_status(int err);
void proto_set_ble_status(int err);
void proto_event_conn(int up, int reason);

#endif /* PTT_PROTO_H_ */
