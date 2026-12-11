---
title: "picopadii"
description: "picopadii: a Rust firmware for arcade pads on the RP2040 and the RP2350. One pad for the PC, the Switch and the Switch 2, with a menu, profiles, an OLED and LEDs."
layout: hextra-home
# The headline, typed again and again (site/layouts/_shortcodes/hero-typed.html):
# each line stays for `hold` ms. `tagline` is the line for screen readers,
# reduced motion and no JavaScript, and where a return visit starts.
hero:
  - { text: "picopadii: one pad, many consoles", hold: 4000, tagline: true }
  - { text: "Hold B1 at plug-in. Now you are a Switch Pro.", hold: 3500 }
  - { text: "↓↘→ + P, the keys read every 50 µs.", hold: 3000 }
  - { text: "Insert coin. Hold Fn for the menu.", hold: 3500 }
---

{{< hextra/hero-badge link="/developers/project/roadmap/" >}}
  <div class="hx:w-2 hx:h-2 hx:bg-primary-400"></div>
  <span>firmware {{< firmware-version >}} · Rust · embassy</span>
  {{< icon name="arrow-circle-right" attributes="height=14" >}}
{{< /hextra/hero-badge >}}

<div class="zs-hero">
<div class="hx:mt-6 hx:mb-6">
{{< hero-typed >}}
</div>

<div class="hx:mb-10">
{{< hextra/hero-subtitle >}}
  picopadii is a firmware for arcade pads with the RP2040 and the RP2350,
  written in Rust. The first pad is the Haute42 COSMOX S16. Hold a key at
  plug-in, and the pad is the controller that your PC or console expects.
{{< /hextra/hero-subtitle >}}
</div>
</div>

<div class="zs-actions">
{{< hextra/hero-button text="Guide" link="/guide/" >}}
{{< hextra/hero-button text="Advanced" link="/advanced/" >}}
{{< hextra/hero-button text="Developers" link="/developers/" >}}
</div>

<div class="hx:mt-10"></div>

<div class="content">

![The Haute42 S16 with picopadii, connected to a PC](guide/images/photos/s16-on-desk.jpg)

</div>

<div class="hx:mt-6"></div>

<div class="content pp-status">

**Status (2026-12-11):** the latest release is
[2026.50](releases.md#202650). The Haute42 S16 runs picopadii every
day. The [roadmap](roadmap.md) gives the state of each milestone.

</div>

<div class="hx:mt-12"></div>

{{< hextra/hero-section >}}What picopadii adds{{< /hextra/hero-section >}}

<div class="hx:mt-6"></div>

{{< hextra/feature-grid >}}
  {{< hextra/feature-card
    title="Rumble as light"
    icon="lightning-bolt"
    subtitle="The pad has no motor, so the keys show the rumble of the game: blink, fire, lightning, earthquake and more, in a colour that you pick. Each profile has its own."
    link="guide/leds/#rumble"
  >}}
  {{< hextra/feature-card
    title="Profiles with keys and lights"
    icon="collection"
    subtitle="16 profiles. Each one holds the key map, turbo and the Fn layer, and also the LED effect, the key colours and the rumble lights. One switch changes all of them."
    link="guide/profiles/"
  >}}
  {{< hextra/feature-card
    title="Settings from a program, while you play"
    icon="switch-horizontal"
    subtitle="padctl, gamepadii or your own program reads and changes the settings over USB at any time. The pad stays a controller. A game launcher can put a profile for one game."
    link="advanced/padctl/"
  >}}
{{< /hextra/feature-grid >}}

<div class="hx:mt-6"></div>

<div class="content pp-status">

Do you know GP2040-CE? See [what picopadii adds](guide/what-picopadii-adds.md):
each difference, checked against the GP2040-CE source.

</div>

<div class="hx:mt-16"></div>

{{< hextra/hero-section >}}Silksong: Sea of Sorrow{{< /hextra/hero-section >}}

<div class="hx:mt-6"></div>

<div class="content">

The owner's profile for Silksong and its expansion Sea of Sorrow: a game
screen with the actions, an LED colour for each action, and a splash of
a harpoon over the waves. The [Silksong page](guide/silksong.md) gives
the key map and the padctl commands that put it on your pad.

![The Silksong game screen: Jump and Attack pressed](guide/images/silksong/game-screen.png)

![The Silksong splash: SILKSONG, SEA OF SORROW, the harpoon over the waves](guide/images/silksong/splash.png)

</div>

<div class="hx:mt-16"></div>

{{< hextra/hero-section >}}Select your mode{{< /hextra/hero-section >}}

<div class="hx:mt-6"></div>

{{< hextra/feature-grid >}}
  {{< hextra/feature-card
    title="A mode for each console"
    icon="desktop-computer"
    subtitle="Switch Pro, Switch 2 Pro, HORI, XInput, XInput++, a HID gamepad and a keyboard. The key that you hold at plug-in selects the mode."
    link="guide/modes/"
  >}}
  {{< hextra/feature-card
    title="The menu"
    icon="menu"
    subtitle="Hold Fn for 3 seconds to open the menu on the screen: the profiles, the LEDs, the rumble lights, the theme and more. Each choice shows before you keep it."
    link="guide/menu/"
  >}}
  {{< hextra/feature-card
    title="Eight OLED themes"
    icon="photograph"
    subtitle="The screen shows each key as you press it. Eight themes with bitmap fonts; the Theme page of the menu shows each one before you keep it."
    link="guide/oled/"
  >}}
  {{< hextra/feature-card
    title="The LEDs"
    icon="light-bulb"
    subtitle="Five effects, colour sets and a colour for each key, the same for all profiles or one for each. The brightness as the eye sees it."
    link="guide/leds/"
  >}}
  {{< hextra/feature-card
    title="padctl"
    icon="terminal"
    subtitle="Read, change and save the settings from a terminal, over the USB cable. The pad stays a controller while you do it."
    link="advanced/padctl/"
  >}}
  {{< hextra/feature-card
    title="Backup and restore"
    icon="archive"
    subtitle="Copy the settings, or the whole flash, to a file on the computer. Put them back later, for example after a factory reset."
    link="advanced/profile-files/"
  >}}
{{< /hextra/feature-grid >}}

<div class="hx:mt-16"></div>

{{< hextra/hero-section >}}The three sections{{< /hextra/hero-section >}}

<div class="hx:mt-6"></div>

{{< hextra/feature-grid >}}
  {{< hextra/feature-card
    title="Guide: for players"
    icon="play"
    subtitle="Set up the pad, select the mode for your console or PC, and use the menu, the profiles, turbo, the LEDs and the screen. You need no program on the computer."
    link="guide/"
  >}}
  {{< hextra/feature-card
    title="Advanced: for power users"
    icon="adjustments"
    subtitle="padctl, profile files, backup and restore, the game slot, key colours, and what each mode reports to the host."
    link="advanced/"
  >}}
  {{< hextra/feature-card
    title="Developers: for hackers"
    icon="code"
    subtitle="Build and flash, the virtual pad, a new board, the hardware rounds, the protocol and field references, the design (§1 to §12) and the project pages."
    link="developers/"
  >}}
{{< /hextra/feature-grid >}}

<div class="hx:mt-6"></div>

<div class="content pp-status">

The configuration program [gamepadii](https://github.com/rdlu/gamepadii)
is an option. The firmware has no web page of its own.

</div>
