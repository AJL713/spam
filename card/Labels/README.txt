# Labels

Add a .png to Labels/GBA, Labels/GBAV, Labels/GB or Labels/GBC at the top of the
card, named after the ROM. Do not add files to System: updates delete them.
Labels are the same on every device.

  Games/GBA/Metroid Fusion.gba  ->  Labels/GBA/Metroid Fusion.png

  Cart              Shape    Size
  GBA               1.94:1   1280 x 661
  Game Boy          1.13:1   1024 x 901
  Game Boy Color    1.12:1   1024 x 901

Other sizes are scaled to fill the label and cropped from the centre.
Cart Studio makes these: https://studio.slot-cfw.fyi


# Shells

Labels/cart_shell.txt sets a cart's shell, one line per game:

  Metroid Fusion = auto 6a3fa0 solid

  Outline   auto, notched or rounded
  Colour    hex RGB
  Finish    solid, clear or glitter
