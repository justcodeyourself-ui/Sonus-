# Sonus 0.4.1 | Windows x64 | 15 December 2026

Sonus now uses Discord application ID 1582281872787116188. The default activity name is Sonus. The default status line requests the application name. Existing custom activity names and song-title overrides remain available.

95 release tests passed, including assertions for the default client ID, activity name and display mode. The installer passed temporary extraction and shortcut verification. No activity was published to Discord. Live Discord rendering, installation and account integration remain unverified.

The following silent playback and navigation evidence and included screenshots are from version 0.4.0. The latest automated test log is in evidence/tests.txt.

~~~text
tray=false media=true viewport=[[0.0 0.0] - [1180.0 760.0]]
tracks=1 playing=true position=0.40533334 duration=18 error=None
paused=true seek=4
resumed=true position=4.501333
handoff cursor=1 playing=true position=0.30933332 plays=2
crossfade cursor=1 playing=true overlap=true
after fade cursor=1 playing=true overlap=false
restored from hidden=true playing=true position=1.216
timed words advancing=true
pointer opened player=true origin=Some(Origin { instant: false, point: [64.0 738.4], screen: [[0.0 0.0] - [1260.0 790.4]], widget: Some((B5D8, [[24.0 725.4] - [125.1 771.4]])) })
pointer returned to search=true
old suggestions discarded=true
denial retains queue=true play reopens access dialog=true stale lyrics ignored=true
accounts opened from settings=true
scroll 1607 [0.0, 0.0, 0.0]
scroll 1612 [24.704752, 0.0, 0.0]
scroll 1624 [114.53229, 0.0, 0.0]
scroll 1664 [160.00003, 0.0, 0.0]
scroll 1728 [1.7642975e-5, 0.0, 0.0]
scroll 1807 [1.7642975e-5, 0.0, 0.0]
scroll 1815 [1.7642975e-5, 47.05304, 0.0]
switch frame 1834 autoplay=false dirty=true
switch frame 1856 autoplay=true dirty=true
scroll 1865 [1.7642975e-5, 89.12755, 0.0]
scroll 1925 [0.0, 89.12755, 160.00003]
autoplay advanced=true playing=true queue=[0, 1]
sidebar instant=true
qa-nav opened=true click=[36.4 463.8] origin=[36.4 463.8] error=0
qa-tile opened=true click=[667.3 182.6] origin=[667.3 182.6] error=0
tile back=true
nav back=true
139 intervals, median 6.94 ms, p95 8.77 ms, max 29.05 ms
~~~
