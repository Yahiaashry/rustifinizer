#include "vector_math.hpp"
#include <iostream>

int main() {
    Vec3 position{1.0, 2.0, 3.0};
    Vec3 velocity{0.5, -1.0, 2.0};

    Vec3 next_pos = position.add(velocity);
    Vec3 normal = cross(position, velocity).normalized();
    double alignment = dot(position, velocity);
    double speed = magnitude(velocity);
    double travel = distance(position, next_pos);
    Vec3 midpoint = lerp(position, next_pos, 0.5);

    std::cout << "Next position: " << next_pos.format() << "\n";
    std::cout << "Normal:        " << normal.format() << "\n";
    std::cout << "Dot product:   " << alignment << "\n";
    std::cout << "Speed:         " << speed << "\n";
    std::cout << "Travel dist:   " << travel << "\n";
    std::cout << "Midpoint:      " << midpoint.format() << "\n";
    return 0;
}
