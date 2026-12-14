# SPDX-License-Identifier: Apache-2.0

cmake_minimum_required(VERSION 3.20.0)
find_package(Zephyr REQUIRED HINTS $ENV{ZEPHYR_BASE})
project(ptt_pedal)

target_sources(app PRIVATE
  src/main.c
  src/usb.c
  src/hid.c
  src/hid_desc.c
  src/ble.c
  src/hosts.c
  src/panel.c
  src/pedal.c
  src/proto.c
  src/cfg.c
  src/store.c
  src/actions.c
  src/macro.c
)
