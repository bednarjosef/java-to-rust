/** Loops that go from each thing to the next one, which the test of the loop asks for. */
public class OneAfterAnother {
    static class Room {
        final String name;
        final int size;
        Room next;
        Room above;
        int visits;

        Room(String name, int size, Room above) {
            this.name = name;
            this.size = size;
            this.above = above;
        }

        Room getAbove() {
            return above;
        }

        /** The next room of at least that size, or null. */
        Room larger(int least) {
            Room room = this;
            while ((room = room.next) != null) {
                if (room.size >= least) {
                    return room;
                }
            }
            return null;
        }

        int depth() {
            Room room = this;
            int depth = 0;
            while ((room = room.getAbove()) != null && depth < 5) {
                depth++;
                room.visits++;
            }
            return depth;
        }

        String way() {
            StringBuilder way = new StringBuilder(name);
            Room at = this;
            while ((at = at.getAbove()) != null) {
                if (at.size == 0) {
                    continue;
                }
                way.append(" < ").append(at.name);
            }
            return way.toString();
        }
    }

    /** The last one is asked for after the loop: there is none. */
    static String last(Room room) {
        while ((room = room.next) != null) {
            if (room.name.startsWith("h")) {
                break;
            }
        }
        return room == null ? "none" : room.name;
    }

    static int steps(int from) {
        Integer number = from;
        int steps = 0;
        while ((number = smaller(number)) != null) {
            steps += number;
        }
        return steps;
    }

    static Integer smaller(int number) {
        return number > 2 ? number / 2 : null;
    }

    public static void main(String[] args) {
        Room house = new Room("house", 90, null);
        Room floor = new Room("floor", 0, house);
        Room kitchen = new Room("kitchen", 12, floor);
        Room hall = new Room("hall", 30, floor);
        Room bath = new Room("bath", 6, hall);
        kitchen.next = hall;
        hall.next = bath;
        System.out.println(kitchen.larger(20).name + " " + (bath.larger(1) == null) + " " + (kitchen.larger(99) == null));
        System.out.println(bath.depth() + " " + house.depth() + " " + house.visits + " " + floor.visits);
        System.out.println(bath.way() + ", " + kitchen.way());
        System.out.println(last(kitchen) + " " + last(hall));
        System.out.println(steps(40) + " " + steps(1));
    }
}
