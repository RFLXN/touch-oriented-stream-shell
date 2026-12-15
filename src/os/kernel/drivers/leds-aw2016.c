// SPDX-License-Identifier: GPL-2.0
/*
 * 토스 프론트의 3채널 LED 구동 칩 Awinic AW2016(I2C7 0x64). 순정 DT에는 "awinic,aw2015_led"로 적혀 있지만
 * 칩 ID가 0x09이고 레지스터 배치가 AW2013과 같은 AW2016이다(메인라인에는 이 칩의 드라이버가 없다).
 *
 * 채널 배선(기기에서 확인): 0 = 전원 표시등 초록, 1 = 앞면 카메라 옆 LED(초록), 2 = 전원 표시등 빨강.
 *
 * 칩이 꺼져 있거나 충전 표시 모드(GCR1의 CHGDIS 비트가 0)이면 하드웨어가 채널 0을 직접 켠다. 순정 상태에서 전원 표시등이
 * 늘 초록인 이유가 이것이며, 이 모드에서는 다른 채널을 켜도 불이 들어오지 않는다. 그래서 드라이버는 프로브할 때
 * 칩을 켜고 충전 표시 모드를 끈 뒤 세 채널을 모두 LED 장치로 넘겨받는다. 전원 표시등은 DT의 default-state로 다시 켠다.
 * 드라이버를 내리거나 시스템을 끌 때는 칩을 끄고 충전 표시 모드로 되돌려, 커널이 없는 동안에도 전원 표시등이 평소처럼 켜지게 한다.
 *
 * 밝기는 채널 PWM(0~255)에 그대로 쓰고, 채널 전류 설정(LCFG)은 최대(0x0f)로 고정한다. 이 조합에서 PWM 0x40이
 * 충전 표시 모드의 전원 표시등과 같은 밝기였고 0xff는 눈이 부실 만큼 밝았으므로, 필요한 LED는 DT의 max-brightness로 상한을 둔다.
 */

#include <linux/i2c.h>
#include <linux/leds.h>
#include <linux/mod_devicetable.h>
#include <linux/module.h>
#include <linux/mutex.h>
#include <linux/of.h>

#define AW2016_MAX_LEDS 3

#define AW2016_RSTR 0x00
#define AW2016_CHIP_ID 0x09

#define AW2016_GCR1 0x01
#define AW2016_GCR1_CHIPEN BIT(0)
#define AW2016_GCR1_CHGDIS BIT(1)

#define AW2016_LEDEN 0x30
#define AW2016_LCFG(x) (0x31 + (x))
#define AW2016_LCFG_CURRENT 0x0f
#define AW2016_PWM(x) (0x34 + (x))

struct aw2016;

struct aw2016_led {
	struct aw2016 *chip;
	struct led_classdev cdev;
	u32 num;
};

struct aw2016 {
	struct i2c_client *client;
	struct mutex lock;
	u8 leden;
	struct aw2016_led leds[AW2016_MAX_LEDS];
};

static int aw2016_write(struct aw2016 *chip, u8 reg, u8 val)
{
	return i2c_smbus_write_byte_data(chip->client, reg, val);
}

static int aw2016_brightness_set(struct led_classdev *cdev, enum led_brightness brightness)
{
	struct aw2016_led *led = container_of(cdev, struct aw2016_led, cdev);
	struct aw2016 *chip = led->chip;
	u8 leden;
	int ret;

	mutex_lock(&chip->lock);
	leden = brightness ? chip->leden | BIT(led->num) : chip->leden & ~BIT(led->num);
	ret = aw2016_write(chip, AW2016_PWM(led->num), brightness);
	if (!ret && leden != chip->leden) {
		ret = aw2016_write(chip, AW2016_LEDEN, leden);
		if (!ret)
			chip->leden = leden;
	}
	mutex_unlock(&chip->lock);
	return ret;
}

/** 칩을 끄고 충전 표시 모드로 되돌린다. 이후에는 하드웨어가 전원 표시등을 켠다. */
static void aw2016_release(struct aw2016 *chip)
{
	mutex_lock(&chip->lock);
	aw2016_write(chip, AW2016_LEDEN, 0);
	aw2016_write(chip, AW2016_GCR1, 0);
	chip->leden = 0;
	mutex_unlock(&chip->lock);
}

static void aw2016_release_action(void *data)
{
	aw2016_release(data);
}

static int aw2016_probe(struct i2c_client *client)
{
	struct device *dev = &client->dev;
	struct aw2016 *chip;
	int id, ret, i, n = 0;

	chip = devm_kzalloc(dev, sizeof(*chip), GFP_KERNEL);
	if (!chip)
		return -ENOMEM;
	chip->client = client;
	ret = devm_mutex_init(dev, &chip->lock);
	if (ret)
		return ret;
	i2c_set_clientdata(client, chip);

	id = i2c_smbus_read_byte_data(client, AW2016_RSTR);
	if (id < 0)
		return dev_err_probe(dev, id, "chip id read failed\n");
	if (id != AW2016_CHIP_ID)
		return dev_err_probe(dev, -ENODEV, "unexpected chip id 0x%02x\n", id);

	ret = aw2016_write(chip, AW2016_LEDEN, 0);
	for (i = 0; !ret && i < AW2016_MAX_LEDS; i++) {
		ret = aw2016_write(chip, AW2016_PWM(i), 0);
		if (!ret)
			ret = aw2016_write(chip, AW2016_LCFG(i), AW2016_LCFG_CURRENT);
	}
	if (!ret)
		ret = aw2016_write(chip, AW2016_GCR1, AW2016_GCR1_CHIPEN | AW2016_GCR1_CHGDIS);
	if (ret)
		return dev_err_probe(dev, ret, "chip setup failed\n");
	ret = devm_add_action_or_reset(dev, aw2016_release_action, chip);
	if (ret)
		return ret;

	for_each_available_child_of_node_scoped(dev->of_node, child) {
		struct led_init_data init_data = {};
		struct aw2016_led *led;
		u32 num;

		if (of_property_read_u32(child, "reg", &num) || num >= AW2016_MAX_LEDS) {
			dev_err(dev, "%pOF: invalid reg\n", child);
			continue;
		}
		if (n >= AW2016_MAX_LEDS)
			break;
		led = &chip->leds[n++];
		led->chip = chip;
		led->num = num;
		led->cdev.brightness_set_blocking = aw2016_brightness_set;
		init_data.fwnode = of_fwnode_handle(child);

		ret = devm_led_classdev_register_ext(dev, &led->cdev, &init_data);
		if (ret)
			return ret;
		if (led_init_default_state_get(init_data.fwnode) == LEDS_DEFSTATE_ON) {
			led->cdev.brightness = led->cdev.max_brightness;
			aw2016_brightness_set(&led->cdev, led->cdev.brightness);
		}
	}
	return 0;
}

static void aw2016_shutdown(struct i2c_client *client)
{
	aw2016_release(i2c_get_clientdata(client));
}

static const struct of_device_id aw2016_match[] = {
	{ .compatible = "awinic,aw2016" },
	{}
};
MODULE_DEVICE_TABLE(of, aw2016_match);

static struct i2c_driver aw2016_driver = {
	.driver = {
		.name = "leds-aw2016",
		.of_match_table = aw2016_match,
	},
	.probe = aw2016_probe,
	.shutdown = aw2016_shutdown,
};
module_i2c_driver(aw2016_driver);

MODULE_DESCRIPTION("Awinic AW2016 LED driver for the Toss Front");
MODULE_LICENSE("GPL");
