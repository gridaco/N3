// Run with only the moved app's libraries. Finding the files in the ZIP
// alone does not tell us whether OpenUSD can discover or read them.
#include <pxr/usd/usdMtlx/utils.h>

#include <filesystem>
#include <iostream>

int main(int argc, char **argv) {
    const auto &paths = pxr::UsdMtlxStandardLibraryPaths();
    if (argc != 2 || paths.size() != 1 || !std::filesystem::equivalent(paths.front(), argv[1])) {
        std::cerr << "Expected the app's own MaterialX library as the only search path.\n";
        for (const auto &path : paths) {
            std::cerr << path << '\n';
        }
        return 1;
    }
    // The empty name asks OpenUSD for the whole standard library.
    const auto document = pxr::UsdMtlxGetDocument("");
    for (const char *name : {"ND_image_color3", "ND_open_pbr_surface_surfaceshader",
                             "ND_standard_surface_surfaceshader"}) {
        if (!document || !document->getNodeDef(name)) {
            std::cerr << "OpenUSD did not find " << name << '\n';
            return 1;
        }
    }
    std::cout << "OpenUSD read " << document->getNodeDefs().size() << " MaterialX node definitions.\n";
}
