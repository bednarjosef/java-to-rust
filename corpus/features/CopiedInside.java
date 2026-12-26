/** Objects that copy themselves and belong to another object, or keep what was around them. */
public class CopiedInside {
    final String name;

    CopiedInside(String name) {
        this.name = name;
    }

    class State implements Cloneable {
        int depth;
        int[] stack = new int[2];

        void push(int n) {
            stack[depth++] = n;
        }

        State dup() {
            try {
                State out = (State) super.clone();
                out.stack = stack.clone();
                return out;
            } catch (CloneNotSupportedException e) {
                throw new AssertionError(e);
            }
        }

        String show() {
            return name + " " + depth + " " + stack[0] + "," + stack[1];
        }
    }

    abstract static class Shape implements Cloneable {
        int size = 1;

        abstract int area();

        @Override
        public Shape clone() {
            try {
                return (Shape) super.clone();
            } catch (CloneNotSupportedException e) {
                throw new AssertionError(e);
            }
        }
    }

    static Shape bar(int width) {
        return new Shape() {
            @Override
            int area() {
                return width * size;
            }
        };
    }

    static class Square extends Shape {
        @Override
        int area() {
            return size * size;
        }
    }

    public static void main(String[] args) {
        State one = new CopiedInside("one").new State();
        one.push(3);
        State two = one.dup();
        two.push(4);
        System.out.println(one.show() + " | " + two.show());
        Shape bar = bar(5);
        Shape wide = bar.clone();
        wide.size = 3;
        Shape square = new Square();
        square.size = 4;
        Shape other = square.clone();
        square.size = 2;
        System.out.println(bar.area() + " " + wide.area() + " " + square.area() + " " + other.area());
    }
}
