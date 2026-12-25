# Windows resources

`resource.rs` gives both Windows programs their icon, name and version during a build.

`icon.ico` is the icon of the two Windows programs. `icon.res` is the same icon compiled for the linker, so that building needs no extra tools. After changing the picture, run this with MinGW:

```bash
x86_64-w64-mingw32-windres icon.rc -O res -o icon.res
```
