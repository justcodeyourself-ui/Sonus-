# Sonus 0.5.3 verification

Windows x64 release tests passed 101 of 101, including the silent codec fixtures, search matching, stale result rejection, theme persistence and script selection. The setup verification extracted the bundled app and compared its bytes and tested temporary shortcut creation. A full installation was not performed.

The Windows QA run used silent audio. It covered playback, seeking, autoplay, queue handoff, page transitions, scroll, Graphite, local playlist additions and duplicate rejection. Screenshots and results are in the source archive under evidence. The 139 sampled frame intervals had a 6.96 ms median and 9.54 ms 95th percentile. This sample is not a general frame rate guarantee. The tray was unavailable in the test shell and reported an error on shutdown.

The clean-profile Windows Home test at 12 seconds measured a total working set of 181,407,744 bytes compared with 298,127,360 bytes before changes. QueryWorkingSet reported 130,084,864 bytes of resident private pages. Private committed bytes were 187,777,024. The app does not impose a 150 MB process cap. The artwork cache limits retained texture pixels to 20 MiB. Fonts load by script and the app limits concurrent artwork requests. Usage varies with device drivers, resolution, scripts, library and playback.

Cargo check succeeded for x86_64-unknown-linux-gnu, aarch64-apple-darwin and x86_64-apple-darwin. Linking and runtime verification on those hosts remain pending. Live accounts, online search results, external streaming and Discord were not verified in this run.
