// vmod_snap: the probe's commands over a recording, with the game closed.
//
//   vmod_snap <recording folder> "flag 1,3,5 2,4,6" "hits 20" ...
//   vmod_snap <recording folder>            commands from the keyboard, a line each
//
// A recording is what VodkaProbe saved under mods\VodkaProbe\rec\<time>\.
// tools\snap.ps1 finds the newest one by itself.
#include <cstdio>
#include <filesystem>
#include <iostream>
#include <string>

#include <windows.h>

#include "probe.h"
#include "vmod/util.h"

int wmain(int argc, wchar_t** argv) {
    SetConsoleOutputCP(CP_UTF8);
    if (argc < 2) {
        std::printf("usage: vmod_snap <recording folder> [command]...\n");
        return 2;
    }
    probe::Probe probe;
    std::string error;
    if (!probe.open_session(std::filesystem::path(argv[1]), error)) {
        std::printf("%s\n", error.c_str());
        return 1;
    }
    auto run = [&](const std::string& line) {
        std::string out = probe.run(line);
        std::printf("> %s\n%s", line.c_str(), out.c_str());
        if (!out.empty() && out.back() != '\n') std::printf("\n");
        std::fflush(stdout);
    };
    if (argc == 2) {
        run("snaps");
        std::string line;
        while (std::getline(std::cin, line)) {
            if (line == "quit" || line == "exit") break;
            if (!line.empty()) run(line);
        }
        return 0;
    }
    for (int k = 2; k < argc; ++k) run(vmod::narrow(argv[k]));
    return 0;
}
