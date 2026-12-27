#ifndef VECTOR_MATH_HPP
#define VECTOR_MATH_HPP

#include <cmath>
#include <string>

struct Vec3 {
    double x;
    double y;
    double z;

    Vec3 add(const Vec3& other) const;
    Vec3 sub(const Vec3& other) const;
    Vec3 scale(double factor) const;
    double length() const;
    Vec3 normalized() const;
    std::string format() const;
};

double dot(const Vec3& a, const Vec3& b);
Vec3 cross(const Vec3& a, const Vec3& b);
double magnitude(const Vec3& v);
double distance(const Vec3& a, const Vec3& b);
Vec3 lerp(const Vec3& a, const Vec3& b, double t);

#endif // VECTOR_MATH_HPP
