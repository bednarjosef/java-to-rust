import java.util.ArrayList;
import java.util.HashMap;
import java.util.HashSet;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import java.util.Set;

/** Maps by people who say themselves who is the same, asked for somebody who may not be there. */
public class KeysThatMayMiss {
    static class Person {
        final String name;
        Person boss;
        final List<Person> team = new ArrayList<>();

        Person(String name, Person boss) {
            this.name = name;
            this.boss = boss;
            if (boss != null) {
                boss.team.add(this);
            }
        }

        @Override
        public boolean equals(Object other) {
            return other instanceof Person that && name.equalsIgnoreCase(that.name);
        }

        @Override
        public int hashCode() {
            return name.toLowerCase().hashCode();
        }
    }

    /** Asked for people who may be missing; nobody who is missing is ever in it. */
    static class Office {
        private final Map<Person, Integer> rooms = new HashMap<>();
        private final Set<Person> away = new HashSet<>();

        void give(Person p, int room) {
            rooms.put(p, room);
        }

        String roomOf(Person p) {
            Integer room = rooms.get(p);
            return room == null ? "no room" : "room " + room;
        }

        int least(Person p) {
            return Math.min(rooms.getOrDefault(p, 99), rooms.containsKey(p) ? 50 : 60);
        }

        boolean leaves(Person p) {
            Integer room = rooms.remove(p);
            return room != null && away.add(p);
        }

        boolean back(Person p) {
            return away.contains(p) && away.remove(p);
        }
    }

    /** Counts whom people work for: some work for nobody. */
    static Map<Person, List<String>> byBoss(List<Person> all) {
        Map<Person, List<String>> out = new LinkedHashMap<>();
        for (Person p : all) {
            out.computeIfAbsent(p.boss, k -> new ArrayList<>()).add(p.name);
        }
        return out;
    }

    public static void main(String[] args) {
        Person ada = new Person("Ada", null);
        Person bob = new Person("Bob", ada);
        Person cid = new Person("Cid", ada);
        Person dan = new Person("Dan", bob);
        List<Person> all = List.of(ada, bob, cid, dan, new Person("BOB", cid));
        Office office = new Office();
        office.give(ada, 1);
        office.give(new Person("bob", null), 7);
        for (Person p : all) {
            System.out.println(p.name + ": " + office.roomOf(p) + ", boss " + office.roomOf(p.boss) + " " + office.least(p.boss));
        }
        System.out.println(office.leaves(ada.boss) + " " + office.leaves(dan.boss) + " " + office.leaves(bob));
        System.out.println(office.back(ada.boss) + " " + office.back(cid) + " " + office.back(all.get(4)) + " " + office.away.size());
        for (Map.Entry<Person, List<String>> e : byBoss(all).entrySet()) {
            System.out.println((e.getKey() == null ? "nobody" : e.getKey().name) + " " + e.getValue());
        }
        System.out.println(byBoss(all).get(null).size() + " " + byBoss(all).containsKey(dan) + " " + ada.team.size());
    }
}
