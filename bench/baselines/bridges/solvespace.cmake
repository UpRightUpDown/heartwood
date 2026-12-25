# SolveSpace's build only works as the top project. So it is that, and this file, which
# CMAKE_PROJECT_solvespace_INCLUDE names, adds our bridge to it at the end.
set(BRIDGE ${CMAKE_CURRENT_LIST_DIR})
cmake_language(DEFER CALL add_library solvespace_bridge SHARED EXCLUDE_FROM_ALL ${BRIDGE}/solvespace.cpp)
cmake_language(DEFER CALL target_link_libraries solvespace_bridge PRIVATE solvespace-core solvespace-headless)
# Its solver for sketches is a library of its own, with other settings for the same files.
cmake_language(DEFER CALL add_library solvespace_sketch SHARED EXCLUDE_FROM_ALL ${BRIDGE}/sketch.cpp)
cmake_language(DEFER CALL target_link_libraries solvespace_sketch PRIVATE slvs-interface)
# SolveSpace itself is C++11, and our bridge is not.
cmake_language(DEFER CALL set_target_properties solvespace_bridge PROPERTIES CXX_STANDARD 20)
