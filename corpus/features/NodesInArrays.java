/** Objects that hold others of their own kind in an array of a fixed length, directly and through another class. */
public class NodesInArrays {
    static class Quad {
        final int size;
        final Quad[] parts = new Quad[4];

        Quad(int size) {
            this.size = size;
            if (size > 1) {
                for (int i = 0; i < parts.length; i++) {
                    if ((size + i) % 3 != 0) {
                        parts[i] = new Quad(size / 2);
                    }
                }
            }
        }

        int count() {
            int n = 1;
            for (Quad part : parts) {
                if (part != null) {
                    n += part.count();
                }
            }
            return n;
        }

        int depth() {
            int most = 0;
            for (Quad part : parts) {
                if (part != null) {
                    most = Math.max(most, part.depth());
                }
            }
            return most + 1;
        }
    }

    static class Room {
        final String name;
        final Door[] doors = new Door[2];

        Room(String name) {
            this.name = name;
        }
    }

    static class Door {
        final Room to;
        final int width;

        Door(Room to, int width) {
            this.to = to;
            this.width = width;
        }
    }

    static int widths(Room room) {
        int sum = 0;
        for (Door door : room.doors) {
            if (door != null) {
                sum += door.width + widths(door.to);
            }
        }
        return sum;
    }

    public static void main(String[] args) {
        Quad root = new Quad(16);
        System.out.println(root.count() + " parts, " + root.depth() + " deep, of " + root.size);

        Room hall = new Room("hall");
        Room kitchen = new Room("kitchen");
        Room cellar = new Room("cellar");
        kitchen.doors[0] = new Door(cellar, 7);
        hall.doors[1] = new Door(kitchen, 9);
        hall.doors[0] = new Door(new Room("yard"), 20);
        System.out.println(hall.name + " " + widths(hall));
        System.out.println(hall.doors[1].to.name + " " + widths(kitchen));
        System.out.println(cellar.doors[0] == null);
    }
}
