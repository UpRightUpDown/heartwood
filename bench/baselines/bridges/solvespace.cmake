# SolveSpace's build only works as the top project. So it is that, and this file, which
# CMAKE_PROJECT_solvespace_INCLUDE names, adds our bridge to it at the end.
set(BRIDGE ${CMAKE_CURRENT_LIST_DIR})
cmake_language(DEFER CALL add_library solvespace_bridge SHARED EXCLUDE_FROM_ALL ${BRIDGE}/solvespace.cpp)
cmake_language(DEFER CALL target_link_libraries solvespace_bridge PRIVATE solvespace-core solvespace-headless)
# SolveSpace asks for C++11, and the bridge needs more.
cmake_language(DEFER CALL set_target_properties solvespace_bridge PROPERTIES CXX_STANDARD 17 CXX_STANDARD_REQUIRED ON)
