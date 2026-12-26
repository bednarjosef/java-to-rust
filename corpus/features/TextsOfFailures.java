/** Failures that tell the name they were about: one that ends the program, and one that is caught. */
public class TextsOfFailures {
    static class Malformed extends RuntimeException {
        Malformed(String name) {
            super(name);
        }
    }

    static class Unknown extends RuntimeException {
        Unknown(String name) {
            super(name);
        }
    }

    static int size(String name) {
        if (name.isEmpty()) {
            throw new Malformed(name);
        }
        for (int i = 0; i < name.length(); i++) {
            if (name.charAt(i) == ' ') {
                throw new Malformed(name);
            }
        }
        int one = 1;
        if (one == 2) {
            return 0;
        }
        return name.equals("small") ? new int[] {one, 7}[0] : name.equals("large") ? 3 : 0;
    }

    static int known(String name) {
        int size = size(name);
        if (size == 0) {
            throw new Unknown(name);
        }
        return size;
    }

    public static void main(String[] args) {
        for (String name : "small huge large".split(" ")) {
            try {
                System.out.println(name + " is " + known(name));
            } catch (Unknown e) {
                System.out.println("nobody knows " + e.getMessage());
            }
        }
    }
}
