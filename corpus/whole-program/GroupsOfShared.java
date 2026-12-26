import java.util.ArrayList;
import java.util.Collections;
import java.util.HashSet;
import java.util.LinkedHashMap;
import java.util.LinkedHashSet;
import java.util.List;
import java.util.Map;
import java.util.Objects;
import java.util.Set;
import java.util.stream.Collectors;

/** Streams that are gathered by places which say themselves what is equal, and which several share. */
public class GroupsOfShared {
    static final class Place {
        final String name;
        final int floor;
        Place under;
        int visits;

        Place(String name, int floor) {
            this.name = name;
            this.floor = floor;
        }

        @Override
        public boolean equals(Object other) {
            return other instanceof Place place && place.name.equals(name) && place.floor == floor;
        }

        @Override
        public int hashCode() {
            return Objects.hash(name, floor);
        }

        @Override
        public String toString() {
            return name + floor;
        }
    }

    static final class Meeting {
        final String about;
        final Place where;
        final int people;

        Meeting(String about, Place where, int people) {
            this.about = about;
            this.where = where;
            this.people = people;
        }
    }

    static final class Route {
        final List<Place> stops;

        Route(List<Place> stops) {
            this.stops = stops;
        }

        @Override
        public boolean equals(Object other) {
            return other instanceof Route route && route.stops.equals(stops);
        }

        @Override
        public int hashCode() {
            return stops.hashCode();
        }
    }

    private final List<Meeting> meetings = new ArrayList<>();

    Place meet(String about, Place where, int people) {
        where.visits++;
        meetings.add(new Meeting(about, where, people));
        return where;
    }

    Map<Place, List<String>> plans() {
        return meetings.stream().collect(Collectors.groupingBy(
                m -> m.where, LinkedHashMap::new, Collectors.mapping(m -> m.about, Collectors.toList())));
    }

    Map<Place, Integer> seats() {
        Map<Place, Integer> seats = new LinkedHashMap<>();
        for (Meeting m : meetings) {
            seats.merge(m.where, m.people, Math::max);
        }
        return seats;
    }

    Map<String, Set<Place>> spread() {
        return meetings.stream().collect(Collectors.groupingBy(
                m -> m.about, LinkedHashMap::new, Collectors.mapping(m -> m.where, Collectors.toCollection(LinkedHashSet::new))));
    }

    long places() {
        return meetings.stream().map(m -> m.where).distinct().count();
    }

    Map<Place, Integer> hours() {
        Map<Place, Integer> hours = new LinkedHashMap<>();
        for (Meeting m : meetings) {
            hours.compute(m.where, (where, before) -> before == null ? where.floor : before + 10);
        }
        for (Meeting m : meetings) {
            hours.computeIfPresent(m.where, (where, before) -> before > 11 ? null : before + where.floor);
        }
        return hours;
    }

    Map<Place, List<String>> notes() {
        Map<Place, List<String>> notes = new LinkedHashMap<>();
        for (Meeting m : meetings) {
            notes.compute(m.where, (where, before) -> {
                List<String> all = before == null ? new ArrayList<>() : before;
                all.add(m.about + all.size());
                return all.size() > 2 ? null : all;
            });
        }
        return notes;
    }

    static boolean apart(List<Place> some, Set<Place> others) {
        return Collections.disjoint(some, others);
    }

    public static void main(String[] args) {
        GroupsOfShared week = new GroupsOfShared();
        Place hall = new Place("hall", 1);
        Place attic = new Place("attic", 3);
        attic.under = hall;
        week.meet("budget", hall, 8);
        week.meet("music", attic, 5);
        Place sameHall = week.meet("music", new Place("hall", 1), 12);
        week.meet("budget", attic.under, 3);
        week.meet("music", new Place("hall", 2), 4).under = attic;
        for (Map.Entry<Place, List<String>> plan : week.plans().entrySet()) {
            System.out.println(plan.getKey() + ": " + String.join(", ", plan.getValue()));
        }
        week.seats().forEach((place, people) -> System.out.println(place + " takes " + people));
        week.spread().forEach((about, places) -> System.out.println(about + " in " + places));
        System.out.println(week.places() + " places, " + hall.visits + " and " + sameHall.visits + " visits");
        week.hours().forEach((place, hours) -> System.out.println(place + " for " + hours));
        System.out.println(week.notes());

        List<Place> tour = List.of(hall, attic, sameHall);
        System.out.println(Collections.frequency(tour, new Place("hall", 1)));
        Set<Place> seen = new HashSet<>(tour);
        System.out.println(apart(List.of(new Place("hall", 2)), seen) + " " + apart(tour, seen) + " " + seen.size());
        Set<Route> routes = new HashSet<>();
        System.out.println(routes.add(new Route(tour)) + " " + routes.add(new Route(List.of(sameHall, attic, hall)))
                + " " + routes.add(new Route(List.of(attic, hall))));
        Map<Place, String> doors = tour.stream().distinct().collect(Collectors.toMap(p -> p, p -> p.name.toUpperCase()));
        System.out.println(doors.get(new Place("attic", 3)) + " " + doors.get(new Place("attic", 4)) + " " + doors.size());
    }
}
