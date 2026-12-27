cmake_minimum_required(VERSION 3.16)
project(cpp_engine VERSION 1.0.0 LANGUAGES CXX)

set(CMAKE_CXX_STANDARD 17)
set(CMAKE_CXX_STANDARD_REQUIRED ON)

add_executable(cpp_engine
    src/vector_math.cpp
    src/main.cpp
)

target_include_directories(cpp_engine PRIVATE include)
