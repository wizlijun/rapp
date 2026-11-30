cmake_minimum_required(VERSION 3.22)
project(rapp_rime CXX)

# fcitx5-android's prebuilt static libraries (scripts/fetch.sh --android puts them here).
set(PRE ${CMAKE_CURRENT_SOURCE_DIR}/../../../prebuilt)
if(NOT EXISTS ${PRE}/librime/${ANDROID_ABI}/lib/librime.a)
  message(FATAL_ERROR "没有 librime：先跑 gui/packages/rapp_rime/scripts/fetch.sh --android")
endif()

set(CMAKE_CXX_STANDARD 17)
add_library(rapp_rime SHARED rime_jni.cc)
target_include_directories(rapp_rime PRIVATE ${PRE}/librime/${ANDROID_ABI}/include)

set(LIBS
  librime/${ANDROID_ABI}/lib/librime.a
  lua/${ANDROID_ABI}/lib/liblua_static.a
  opencc/${ANDROID_ABI}/lib/libopencc.a
  marisa/${ANDROID_ABI}/lib/libmarisa.a
  leveldb/${ANDROID_ABI}/lib/libleveldb.a
  yaml-cpp/${ANDROID_ABI}/lib/libyaml-cpp.a
  glog/${ANDROID_ABI}/lib/libglog.a
  boost/${ANDROID_ABI}/lib/libboost_iostreams.a
  boost/${ANDROID_ABI}/lib/libboost_container.a
  boost/${ANDROID_ABI}/lib/libboost_random.a
  zstd/${ANDROID_ABI}/lib/libzstd.a
)
list(TRANSFORM LIBS PREPEND ${PRE}/)
# The static libraries reference each other; a group resolves them in any order.
target_link_libraries(rapp_rime PRIVATE -Wl,--start-group ${LIBS} -Wl,--end-group log z)
# Only the JNI entry points are needed outside; drop everything unused.
target_link_options(rapp_rime PRIVATE -Wl,--gc-sections -Wl,--exclude-libs,ALL)
