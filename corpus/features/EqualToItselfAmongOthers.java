/** Shapes that say what they are equal to, next to shapes that leave it to Object. */
public class EqualToItselfAmongOthers {
    interface Shape {
        int area();
    }

    static class Circle implements Shape {
        final int radius;

        Circle(int radius) {
            this.radius = radius;
        }

        public int area() {
            return 3 * radius * radius;
        }

        @Override
        public boolean equals(Object other) {
            return other instanceof Circle circle && circle.radius == radius;
        }

        @Override
        public int hashCode() {
            return radius * 17;
        }
    }

    static class Square implements Shape {
        int side;

        Square(int side) {
            this.side = side;
        }

        public int area() {
            return side * side;
        }

        void grow() {
            side++;
        }
    }

    static class Animal {
        final String name;

        Animal(String name) {
            this.name = name;
        }

        @Override
        public boolean equals(Object other) {
            if (other == null) {
                return false;
            }
            if (!(other instanceof Animal)) {
                return false;
            }
            return name.equals(((Animal) other).name);
        }

        @Override
        public int hashCode() {
            return name.hashCode();
        }
    }

    static class Cat extends Animal {
        int lives = 9;

        Cat(String name) {
            super(name);
        }
    }

    static int places(Shape[] shapes, Shape of) {
        int places = 0;
        for (Shape shape : shapes) {
            if (shape.equals(of)) {
                places++;
            }
        }
        return places;
    }

    public static void main(String[] args) {
        Square square = new Square(3);
        Shape[] shapes = {new Circle(2), square, new Circle(2), new Square(3)};
        for (Shape shape : shapes) {
            System.out.println(shape.area() + " is there " + places(shapes, shape) + " times");
        }
        square.grow();
        System.out.println(places(shapes, square) + " " + shapes[1].area());
        System.out.println(shapes[0].hashCode() + " " + (shapes[1].hashCode() == shapes[1].hashCode()));
        Animal cat = new Cat("Tom");
        Animal other = new Animal("Tom");
        System.out.println(cat.equals(other) + " " + other.equals(cat) + " " + cat.equals(null) + " "
                + cat.equals(new Animal("Jerry")) + " " + (cat.hashCode() == other.hashCode()));
    }
}
