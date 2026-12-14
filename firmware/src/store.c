/*
 * SPDX-License-Identifier: Apache-2.0
 */

#include "store.h"

#include <errno.h>

#include <zephyr/drivers/flash.h>
#include <zephyr/storage/flash_map.h>

#define STORE_COPY_SIZE 4096U
#define STORE_OFF_A     0U
#define STORE_OFF_B     4096U
#define STORE_OFF_HOSTS 8192U

static const struct flash_area *fa;

static bool copy_valid(const config_t *cfg)
{
	uint32_t crc;

	if (cfg->magic != CFG_MAGIC || cfg->version != CFG_VERSION ||
	    cfg->size != sizeof(config_t)) {
		return false;
	}

	crc = cfg->crc;

	return cfg_crc(cfg) == crc;
}

static int read_copy(off_t off, config_t *out)
{
	int err;

	err = flash_area_read(fa, off, out, sizeof(*out));
	if (err) {
		return err;
	}

	return copy_valid(out) ? 0 : -EINVAL;
}

int store_init(void)
{
	return flash_area_open(FIXED_PARTITION_ID(ptt_partition), &fa);
}

int store_load(config_t *cfg)
{
	config_t a;
	config_t b;

	if (fa == NULL) {
		return -ENODEV;
	}

	int err_a = read_copy(STORE_OFF_A, &a);
	int err_b = read_copy(STORE_OFF_B, &b);

	if (err_a && err_b) {
		return -ENOENT;
	}
	if (err_a) {
		*cfg = b;
		return 0;
	}
	if (err_b) {
		*cfg = a;
		return 0;
	}

	*cfg = (a.seq >= b.seq) ? a : b;

	return 0;
}

int store_load_hosts(void *data, size_t len)
{
	if (fa == NULL) {
		return -ENODEV;
	}

	return flash_area_read(fa, STORE_OFF_HOSTS, data, len);
}

int store_save_hosts(const void *data, size_t len)
{
	int err;

	if (fa == NULL) {
		return -ENODEV;
	}

	err = flash_area_erase(fa, STORE_OFF_HOSTS, STORE_COPY_SIZE);
	if (err) {
		return err;
	}

	return flash_area_write(fa, STORE_OFF_HOSTS, data, len);
}

int store_save(config_t *cfg)
{
	off_t off;
	int err;

	if (fa == NULL) {
		return -ENODEV;
	}

	cfg->magic = CFG_MAGIC;
	cfg->version = CFG_VERSION;
	cfg->size = sizeof(*cfg);
	cfg->seq++;
	cfg->crc = 0;
	cfg->crc = cfg_crc(cfg);

	off = (cfg->seq % 2U) ? STORE_OFF_A : STORE_OFF_B;

	err = flash_area_erase(fa, off, STORE_COPY_SIZE);
	if (err) {
		return err;
	}

	err = flash_area_write(fa, off, cfg, sizeof(*cfg));
	if (err) {
		return err;
	}

	/* Verify what was actually written. */
	config_t check;

	err = read_copy(off, &check);
	if (err || check.crc != cfg->crc || check.seq != cfg->seq) {
		return err ? err : -EIO;
	}

	return 0;
}
