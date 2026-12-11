---
title: "The LEDs"
weight: 14
description: "The LEDs under the keys: the effects, the colour sets, the brightness, rumble as light, and the signs that the LEDs show."
---

Each of the 16 large keys has an LED under it. The 5 small keys of the
top row have no LED: <kbd>TURBO</kbd>, <kbd>A2</kbd>, <kbd>A1</kbd>
(Home), <kbd>S1</kbd> and <kbd>S2</kbd>.

![The LEDs under the keys, and the main screen at the left](images/photos/s16-oled-and-leds.jpg)

The LEDs have three settings: the **effect** (how the lights move), the
**colours** (which colours they use), and the **brightness**. Any effect
works with any colours.

## Change the LEDs

{{< tabs >}}
{{< tab name="The menu" >}}
1. Hold <kbd>TURBO</kbd> for 3 seconds. Select **LEDs**.
2. <kbd>UP</kbd> and <kbd>DOWN</kbd> select a row: Effect, Colours or
   Brightness.
3. <kbd>LEFT</kbd> and <kbd>RIGHT</kbd> change the value. The LEDs show
   it at once. <kbd>B1</kbd> on Effect or Colours opens a list of all the
   values.
4. Press <kbd>S2</kbd> to keep the values, then **Save**.
{{< /tab >}}
{{< tab name="The quick settings" >}}
Hold <kbd>TURBO</kbd> and press <kbd>S2</kbd>. Then:

- <kbd>UP</kbd> (Efx): the next effect.
- <kbd>B1</kbd> (Col-) and <kbd>B2</kbd> (Col+): the previous or next colours.
- <kbd>R2</kbd> (Bri-) and <kbd>L2</kbd> (Bri+): the brightness down or up.
- <kbd>RIGHT</kbd> (LED): the LEDs off, or on at the last brightness.
- <kbd>A2</kbd>: save.
{{< /tab >}}
{{< /tabs >}}

![The LEDs page of the menu](images/oled/menu-leds.png)

## The effects

| Effect | What the LEDs do |
|---|---|
| Pressed (factory) | Each key in its colour; a pressed key in its pressed colour (white with the default colours). |
| Static | Each key in its colour. A press changes nothing. |
| Rainbow | The colours move across the keys, from left to right. |
| Chase | A bright key runs from key to key. |
| Ripple | A press starts a ring that spreads to the keys around it. |

The menu's first value is **From profile**: then each profile uses its
own effect and colours. This is the factory setting.

## The colours

| Colours | |
|---|---|
| Default (factory) | Blue keys, white when pressed. |
| A colour set | Four Colours, Symbols, Lavender, Grape, Clear Purple, Glacier, Clear Pink, Dot Matrix, Brick, Primary, Big Green, Indigo, Jewels, Arcade Four, Red Trio, Violet Six, Pastels. |
| A custom preset | `Preset 1` and up: colours that you make on the computer. See [key colours and custom presets](../advanced/key-colours.md). |

A colour set colours a key by the button that it sends. Some sets give
one colour to every key; others give a colour to some buttons.

## The brightness

The brightness steps are: off, 1, 7, 10, 15, 20, 30, 40, 50, 60, 70,
80, 90 and 100 %. The factory brightness is 67 %. The percent is the
brightness that the eye sees: 10 % looks like a tenth of full.

{{< callout type="warning" >}}
Below 20 % the LEDs can show only a few colours, and a colour can change
its hue. The screen shows a warning mark (a triangle with "!") before
the value from 1 % to 19 %. A low brightness is still allowed.
{{< /callout >}}

![The brightness message with the warning mark](images/oled/layer-banner-dim.png)

## Rumble

The pad has no motor. When a game rumbles, the LEDs show it: in the
factory profile the keys blink. The strength of the rumble changes the
blink.

Rumble works in the Xbox, XInput++, Switch Pro and Switch 2 Pro modes.
The HID, Keyboard and Switch (HORI) modes get no rumble from the host.

The menu's **Rumble** page sets how the active profile shows rumble:

![The Rumble page of the menu](images/oled/menu-rumble.png)

| Row | Values |
|---|---|
| Effect | Off, Dim, Colour, Blink (factory), Blink rate, Blink depth, Blink dim, Fast rainbow, Fast chase, Earthquake, Lightning, Fire, Glacier melt |
| Colour | The effect's own colour, or Teal, White, Red, Orange, Yellow, Green, Cyan, Blue, Indigo, Purple, Pink |
| Speed | 0 to 100, in steps of 10 |

While the page is open, the LEDs show the choice as under a strong
rumble, so you can see it with no game. In a mode with no rumble the
page says `Mode has no rumble`, but it still changes the profile.

## Other signs on the LEDs

| You see | Meaning |
|---|---|
| A turbo key blinks while you hold it | Turbo presses. See [turbo](turbo-and-zen.md). |
| All the LEDs at 10 % | The zen mode, state Zen. See [the zen mode](turbo-and-zen.md#the-zen-mode). |
| All the LEDs off, the screen off | The zen mode, state Off, or the console or PC sleeps. |
| Every key blinks white 3 times | The wake sign: you pressed Home while the console or PC sleeps. See [sleep and wake](modes/switch.md#sleep-and-wake). |

More: [design §6.5, the lights](../design/architecture.md),
[design §7.1, the LED settings](../design/configuration.md#71-schema).
