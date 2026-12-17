# Resistance 2 Android native build: libSDL2.so and libmain.so for arm64-v8a.
# Configured and built by android/build.sh.
#
#   -DPS3RECOMP_DIR=<toolkit>        the patched toolkit (ps3recomp/)
#   -DRECOMP_DIR=<lift>              recompiled/BCUS98120 (tools/rebuild.sh)
#   -DSPU_DIR=<spu>                  port/spu (tools/rebuild.sh spu)
#   -DRES_SDL2_SOURCE=<SDL2 source>  SDL 2.32 release tree
#   -DRES_GLSLANG_SOURCE=<glslang>   glslang 15 release tree
cmake_minimum_required(VERSION 3.20)
project(Resistance2Android C CXX)
set(CMAKE_POSITION_INDEPENDENT_CODE ON)

if(NOT ANDROID OR NOT CMAKE_ANDROID_ARCH_ABI STREQUAL "arm64-v8a" AND NOT ANDROID_ABI STREQUAL "arm64-v8a")
    message(FATAL_ERROR "android/ is the arm64-v8a build: use the NDK toolchain with ANDROID_ABI=arm64-v8a")
endif()

foreach(v RES_SDL2_SOURCE RES_GLSLANG_SOURCE)
    if(NOT EXISTS "${${v}}/CMakeLists.txt")
        message(FATAL_ERROR "${v} does not point at a source tree (${${v}})")
    endif()
endforeach()

# Keep NDK builds lean on disk and RAM: disable DWARF debug info (-g0) on
# third-party static libs (glslang/SPIRV-Tools otherwise bloat to ~700 MB).
add_compile_options(-g0)

# SDL2 as the shared library SDLActivity loads (libSDL2.so).
set(SDL_SHARED ON  CACHE BOOL "" FORCE)
set(SDL_STATIC OFF CACHE BOOL "" FORCE)
set(SDL_TEST   OFF CACHE BOOL "" FORCE)
add_subdirectory("${RES_SDL2_SOURCE}" sdl2)

# glslang + SPIRV-Tools (static) for HLSL -> SPIR-V legalization and
# optimization on the device (required for Adreno's shader compiler).
if(NOT IS_DIRECTORY "${RES_GLSLANG_SOURCE}/External/spirv-tools/external/spirv-headers/include")
    message(FATAL_ERROR "glslang needs SPIRV-Tools in External/spirv-tools and SPIRV-Headers in "
                        "External/spirv-tools/external/spirv-headers")
endif()
set(BUILD_SHARED_LIBS         OFF CACHE BOOL "" FORCE)
set(ENABLE_OPT                ON  CACHE BOOL "" FORCE)
set(ENABLE_HLSL               ON  CACHE BOOL "" FORCE)
set(ENABLE_GLSLANG_BINARIES   OFF CACHE BOOL "" FORCE)
set(ENABLE_SPVREMAPPER        OFF CACHE BOOL "" FORCE)
set(GLSLANG_TESTS             OFF CACHE BOOL "" FORCE)
set(GLSLANG_ENABLE_INSTALL    OFF CACHE BOOL "" FORCE)
set(BUILD_EXTERNAL            ON  CACHE BOOL "" FORCE)
set(SPIRV_SKIP_EXECUTABLES    ON  CACHE BOOL "" FORCE)
set(SPIRV_SKIP_TESTS          ON  CACHE BOOL "" FORCE)
set(SPIRV_WERROR              OFF CACHE BOOL "" FORCE)
set(SKIP_SPIRV_TOOLS_INSTALL  ON  CACHE BOOL "" FORCE)
add_subdirectory("${RES_GLSLANG_SOURCE}" glslang EXCLUDE_FROM_ALL)
foreach(t glslang SPIRV glslang-default-resource-limits SPIRV-Tools-static SPIRV-Tools-opt)
    if(TARGET ${t})
        set_target_properties(${t} PROPERTIES POSITION_INDEPENDENT_CODE ON)
        target_compile_options(${t} PRIVATE -O2 -g0 -w)
    endif()
endforeach()

set(_glslang_shim "${CMAKE_BINARY_DIR}/glslang_shim")
file(MAKE_DIRECTORY "${_glslang_shim}/glslang")
file(CREATE_LINK "${RES_GLSLANG_SOURCE}/SPIRV" "${_glslang_shim}/glslang/SPIRV" SYMBOLIC)
target_include_directories(SPIRV INTERFACE "$<BUILD_INTERFACE:${_glslang_shim}>")

set(PS3RECOMP_RSX_VULKAN ON CACHE BOOL "" FORCE)

add_subdirectory("${CMAKE_CURRENT_SOURCE_DIR}/../port" port)

