import java.util.ArrayList;
import java.util.Arrays;
import java.util.List;
import java.util.Random;
import java.util.function.IntConsumer;

/** Functions that change what is around them, given to methods, and operations that fail in them. */
public class FunctionsThatChange {
    static class Node {
        int key;
        Node child;
        Node parent;

        Node(int key) {
            this.key = key;
        }
    }

    static class Heap {
        Node least;
        int size;

        void insert(int key) {
            Node node = new Node(key);
            node.child = least;
            if (least != null) {
                least.parent = node;
            }
            least = node;
            size++;
        }

        void deleteLeast() {
            if (this.least.child != null) {
                Node child = this.least.child;
                child.parent = null;
                least = child;
                size--;
            } else {
                least = null;
                size = 0;
            }
        }

        void decrease(Node node, int by) {
            node.key -= by;
            if (node.key >= node.parent.key) {
                return;
            }
            size += 100;
        }
    }

    static void tried(String what, Runnable action) {
        try {
            action.run();
            System.out.println(what + ": done");
        } catch (NullPointerException e) {
            System.out.println(what + ": something is missing");
        } catch (IllegalArgumentException e) {
            System.out.println(what + ": not a bound");
        } catch (ArithmeticException e) {
            System.out.println(what + ": divided by zero");
        }
    }

    static void each(int[] numbers, IntConsumer action) {
        for (int number : numbers) {
            action.accept(number);
        }
    }

    static long power(long base, int exponent, long modulus) {
        base = base % modulus;
        long result = 1;
        while (exponent > 0) {
            if (exponent % 2 == 1) {
                result = result * base % modulus;
            }
            base = base * base % modulus;
            exponent /= 2;
        }
        return result;
    }

    /** The first ones stay unless a later one takes their place. */
    static List<Integer> some(int[] numbers, int size, Random random) {
        List<Integer> some = new ArrayList<>();
        for (int i = 0; i < numbers.length; i++) {
            if (i < size) {
                some.add(numbers[i]);
            } else {
                int j = random.nextInt(i + 1);
                if (j < size) {
                    some.set(j, numbers[i]);
                }
            }
        }
        return some;
    }

    public static void main(String[] args) {
        Heap heap = new Heap();
        tried("delete", () -> heap.deleteLeast());
        heap.insert(5);
        heap.insert(4);
        heap.insert(3);
        tried("decrease", () -> heap.decrease(heap.least, 2));
        tried("decrease", () -> heap.decrease(heap.least.child, 9));
        tried("delete", heap::deleteLeast);
        System.out.println(heap.size + " " + heap.least.key);

        int[] numbers = {3, 1, 4, 1, 5, 9, 2, 6};
        int[] sums = new int[2];
        each(numbers, n -> sums[n % 2] += n);
        each(numbers, n -> sums[0]--);
        System.out.println(Arrays.toString(sums));

        Random random = new Random(11);
        tried("bound", () -> System.out.println(random.nextInt(numbers.length) < 8));
        tried("bound", () -> System.out.println(random.nextInt(numbers.length - 8)));
        tried("bound", () -> System.out.println(random.nextInt(3, 2)));
        System.out.println(some(numbers, 3, random));
        tried("power", () -> System.out.println(power(7, 5, 11)));
        tried("power", () -> System.out.println(power(7, 5, 0)));
    }
}
