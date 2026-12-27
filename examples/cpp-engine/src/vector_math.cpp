#include "vector_math.hpp"
#include <sstream>

Vec3 Vec3::add(const Vec3& other) const {
    return Vec3{x + other.x, y + other.y, z + other.z};
}

Vec3 Vec3::sub(const Vec3& other) const {
    return Vec3{x - other.x, y - other.y, z - other.z};
}

Vec3 Vec3::scale(double factor) const {
    return Vec3{x * factor, y * factor, z * factor};
}

double Vec3::length() const {
    return std::sqrt(x * x + y * y + z * z);
}

Vec3 Vec3::normalized() const {
    double len = length();
    if (len == 0.0) {
        return Vec3{0.0, 0.0, 0.0};
    }
    return Vec3{x / len, y / len, z / len};
}

std::string Vec3::format() const {
    std::ostringstream oss;
    oss << "(" << x << ", " << y << ", " << z << ")";
    return oss.str();
}

double dot(const Vec3& a, const Vec3& b) {
    return a.x * b.x + a.y * b.y + a.z * b.z;
}

Vec3 cross(const Vec3& a, const Vec3& b) {
    return Vec3{
        a.y * b.z - a.z * b.y,
        a.z * b.x - a.x * b.z,
        a.x * b.y - a.y * b.x
    };
}

double magnitude(const Vec3& v) {
    return std::sqrt(dot(v, v));
}

double distance(const Vec3& a, const Vec3& b) {
    return magnitude(a.sub(b));
}

Vec3 lerp(const Vec3& a, const Vec3& b, double t) {
    return Vec3{
        a.x + (b.x - a.x) * t,
        a.y + (b.y - a.y) * t,
        a.z + (b.z - a.z) * t
    };
}
