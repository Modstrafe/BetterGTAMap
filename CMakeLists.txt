cmake_minimum_required(VERSION 3.20)
project(vodka_mods VERSION 0.2.0 LANGUAGES CXX)

set(CMAKE_CXX_STANDARD 20)
set(CMAKE_CXX_STANDARD_REQUIRED ON)
set(CMAKE_CXX_EXTENSIONS OFF)

# A shared mod must not need any runtime DLL the player does not already have:
# the C/C++ runtime is linked in statically with both compilers.
if(MSVC)
  set(CMAKE_MSVC_RUNTIME_LIBRARY "MultiThreaded$<$<CONFIG:Debug>:Debug>")
  add_compile_options(/W4 /permissive- /utf-8 /EHsc /wd4100)
else()
  add_compile_options(-Wall -Wextra -Wno-unused-parameter -Wno-cast-function-type)
  add_link_options(-static -static-libgcc -static-libstdc++)
endif()

add_compile_definitions(UNICODE _UNICODE NOMINMAX WIN32_LEAN_AND_MEAN
                        VMOD_VERSION="${PROJECT_VERSION}")

# ---- SDK: what every mod needs (log, JSON, title lookup, scan, calls, hooks, input, the phone)
add_library(vmodsdk STATIC
  sdk/src/util.cpp
  sdk/src/log.cpp
  sdk/src/json.cpp
  sdk/src/title.cpp
  sdk/src/call.cpp
  sdk/src/hook.cpp
  sdk/src/proc.cpp
  sdk/src/ui.cpp
  sdk/src/phone.cpp
  sdk/src/gamephone.cpp
  sdk/src/picture.cpp
  sdk/src/native.cpp
  sdk/src/world.cpp
)
target_include_directories(vmodsdk PUBLIC sdk/include)
target_link_libraries(vmodsdk PUBLIC psapi user32 gdi32 gdiplus ole32 windowscodecs uuid bcrypt)

# ---- Data the mod is built with, as bytes in a header; the editor is built from
# the same files. kCapabilitiesData in capabilities_data.h, and so on.
file(MAKE_DIRECTORY "${CMAKE_BINARY_DIR}/generated")
function(vodka_embed name symbol)
  set(json "${CMAKE_SOURCE_DIR}/sdk/data/${name}.json")
  set_property(DIRECTORY APPEND PROPERTY CMAKE_CONFIGURE_DEPENDS "${json}")
  file(READ "${json}" hex HEX)
  string(REGEX REPLACE "([0-9a-f][0-9a-f])" "0x\\1," bytes "${hex}")
  file(CONFIGURE OUTPUT "${CMAKE_BINARY_DIR}/generated/${name}_data.h"
       CONTENT "// Generated from sdk/data/${name}.json. Do not edit.\nstatic const unsigned char ${symbol}[] = {${bytes}};\n"
       @ONLY)
endfunction()
vodka_embed(capabilities kCapabilitiesData)
vodka_embed(brakes kBrakesData)

# ---- Shop: the logic (no window, no DLL entry) so tests can link it
add_library(shopcore STATIC
  mods/shop/src/catalog.cpp
  mods/shop/src/store.cpp
  mods/shop/src/shop.cpp
  mods/shop/src/menu.cpp
  mods/shop/src/wallet.cpp
  mods/shop/src/purchases.cpp
  mods/shop/src/brakes.cpp
  mods/shop/src/workshop.cpp
  mods/shop/src/capabilities.cpp
  mods/shop/src/package.cpp
  mods/shop/src/stream.cpp
  mods/shop/src/transition.cpp
  mods/shop/src/features.cpp
  mods/shop/src/reload.cpp
  mods/shop/src/premises.cpp
  mods/shop/src/live.cpp
  mods/shop/src/preview.cpp
  mods/shop/src/scan.cpp
  mods/shop/src/gamebridge.cpp
)
target_include_directories(shopcore PUBLIC mods/shop/src)
target_include_directories(shopcore PRIVATE "${CMAKE_BINARY_DIR}/generated")
target_link_libraries(shopcore PUBLIC vmodsdk)

add_executable(property_contract tests/property_contract.cpp)
target_link_libraries(property_contract PRIVATE shopcore)

add_library(VodkaShop SHARED mods/shop/src/dllmain.cpp)
target_link_libraries(VodkaShop PRIVATE shopcore)
set_target_properties(VodkaShop PROPERTIES PREFIX "")

# ---- Template: the smallest mod there is
add_library(HelloVodka SHARED mods/hello/hello.cpp)
target_link_libraries(HelloVodka PRIVATE vmodsdk)
set_target_properties(HelloVodka PROPERTIES PREFIX "")

# ---- Brakes: stronger brakes as a mod of its own (docs/BRAKES.md)
add_library(brakesmod STATIC
  mods/brakes/src/assist.cpp
  mods/brakes/src/garage.cpp
  mods/brakes/src/glow.cpp
  mods/brakes/src/handlers.cpp
  mods/brakes/src/settings.cpp
  mods/brakes/src/shoprow.cpp
  mods/brakes/src/watch.cpp
)
target_include_directories(brakesmod PUBLIC mods/brakes/src)
target_link_libraries(brakesmod PUBLIC shopcore)
add_library(VodkaBrakes SHARED mods/brakes/src/dllmain.cpp)
target_link_libraries(VodkaBrakes PRIVATE brakesmod)
set_target_properties(VodkaBrakes PROPERTIES PREFIX "")

# ---- Probe: a developer's look into the running title (reads, never writes).
# Not part of any package.
add_library(probecore STATIC
  mods/probe/memory.cpp
  mods/probe/snapshot.cpp
  mods/probe/probe.cpp
  mods/probe/watchpoint.cpp
)
target_include_directories(probecore PUBLIC mods/probe)
target_link_libraries(probecore PUBLIC vmodsdk)

add_library(VodkaProbe SHARED mods/probe/dllmain.cpp)
target_link_libraries(VodkaProbe PRIVATE probecore)
set_target_properties(VodkaProbe PROPERTIES PREFIX "")

# ---- TileLab: a developer's experiment with the game's phone (loaded by the
# probe into the running game). Not part of any package.
add_library(TileLab SHARED mods/lab/tilelab.cpp)
target_link_libraries(TileLab PRIVATE vmodsdk)
set_target_properties(TileLab PROPERTIES PREFIX "")

# ---- WorldLab: a developer's experiment with the game's script commands
# (where the player is, a prop made and deleted). Not part of any package.
add_library(WorldLab SHARED mods/lab/worldlab.cpp)
target_link_libraries(WorldLab PRIVATE vmodsdk)
set_target_properties(WorldLab PROPERTIES PREFIX "")

# ---- Tests: no game needed
add_executable(vmod_unit tests/unit/unit.cpp tests/unit/world_tests.cpp tests/unit/estate_tests.cpp
    tests/unit/picture_tests.cpp tests/unit/preview_tests.cpp tests/unit/scan_tests.cpp
    tests/unit/purchase_tests.cpp tests/unit/package_tests.cpp)
target_link_libraries(vmod_unit PRIVATE shopcore probecore)

# A stand-in for the title: mapped under the name the layer gives the real one.
add_library(fake_title SHARED tests/fake_title/fake_title.cpp)
set_target_properties(fake_title PROPERTIES PREFIX "" OUTPUT_NAME "larp-image-00000000fa4e7173")

# The parts of the runtime that decide without a game: streaming, transitions,
# switches, and packages that change while the game runs.
target_sources(vmod_unit PRIVATE tests/unit/stream_tests.cpp tests/unit/transition_tests.cpp
    tests/unit/premises_tests.cpp tests/unit/reload_tests.cpp tests/unit/brakes_tests.cpp)

# A stand-in for the layer: loads mods\*.dll, then the title, then runs frames.
add_executable(vmod_host tests/host/host.cpp)
target_link_libraries(vmod_host PRIVATE vmodsdk probecore)

# ---- What the brake kits do, as tables (docs/BRAKES.md)
add_executable(brakes_table tools/brakes/main.cpp)
target_link_libraries(brakes_table PRIVATE brakesmod)
target_include_directories(vmod_unit PRIVATE tools/brakes)

# VodkaBrakes against a made-up game: a car that the game's commands drive.
target_sources(vmod_unit PRIVATE tests/unit/assist_tests.cpp tests/unit/garage_tests.cpp)
target_link_libraries(vmod_unit PRIVATE brakesmod)
if(MSVC)  # its hand-made code needs a section of its own
  add_library(fake_car SHARED tests/brakes/fake_car.cpp)
  set_target_properties(fake_car PROPERTIES PREFIX "" OUTPUT_NAME "larp-image-00000000b4a4e500")
  add_executable(brakes_host tests/brakes/host.cpp)
  target_link_libraries(brakes_host PRIVATE vmodsdk)
endif()

# ---- The probe's commands over a recording, with the game closed (tools\snap.ps1)
add_executable(vmod_snap tools/snap/main.cpp)
target_link_libraries(vmod_snap PRIVATE probecore)
if(MINGW)
  target_link_options(vmod_host PRIVATE -municode)  # their entry point is wmain
  target_link_options(vmod_snap PRIVATE -municode)
endif()
