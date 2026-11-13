if(NOT TARGET cxx::cxx)
    add_library(cxx::cxx STATIC IMPORTED GLOBAL)
    set_target_properties(cxx::cxx PROPERTIES
        IMPORTED_LOCATION "${DF_LIBCXX_ROOT}/prefab/modules/cxx/libs/android.${ANDROID_ABI}/libcxx.a"
        INTERFACE_INCLUDE_DIRECTORIES "${DF_LIBCXX_ROOT}/prefab/modules/cxx/include")
    include("${DF_LIBCXX_ROOT}/prefab/modules/cxx/include/prefab/cmake-config.cmake")
endif()
