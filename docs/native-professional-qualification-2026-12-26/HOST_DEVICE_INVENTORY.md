# Host device inventory

Windows CIM reported the following devices with status OK during the audit.

| Class | Reported device |
| --- | --- |
| Video | NVIDIA GeForce GTX 1650 |
| Video | Intel UHD Graphics |
| Audio | NVIDIA High Definition Audio |
| Audio | Intel Display Audio |
| Audio | NVIDIA Virtual Audio Device (Wave Extensible) |
| Audio | Realtek High Definition Audio |

The inventory does not identify the selected playback endpoint, its clock,
the active presentation adapter or the monitor's actual output mode.
The native probes establish only the backend and fixture evidence recorded
in their individual reports. Device presence does not qualify physical
playback or display.

Run `Get-CimInstance Win32_SoundDevice` and
`Get-CimInstance Win32_VideoController` to refresh the inventory.
For playback qualification, capture the selected endpoint, device clock,
loopback samples and presented frame timestamps on the same clock origin.
