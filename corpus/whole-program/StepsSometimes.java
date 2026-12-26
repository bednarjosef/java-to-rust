import java.util.List;
import java.util.function.Predicate;
import java.util.stream.Collectors;
import java.util.stream.Stream;

/** Streams that go through a function, which adds a step to them only sometimes. */
public class StepsSometimes {
    record City(String name, int people) {}

    static final class Question {
        final boolean strict;
        private int asked;

        Question(boolean strict) {
            this.strict = strict;
        }

        Predicate<City> test(City home) {
            return city -> {
                asked++;
                return city.people > home.people;
            };
        }
    }

    static Stream<City> larger(Question question, City home, Stream<City> cities) {
        return kept(question, home, cities, question.test(home));
    }

    static <T extends City> Stream<T> kept(Question question, City home, Stream<T> cities, Predicate<? super T> test) {
        question.asked = 0;
        if (question.strict)
            cities = cities.filter(city -> city != home);
        return cities.filter(test);
    }

    static Stream<String> names(List<City> cities, boolean upper, int most) {
        Stream<String> names = cities.stream().map(City::name);
        if (upper) {
            names = names.map(String::toUpperCase);
        }
        if (most > 0) {
            names = names.limit(most);
        }
        return names.sorted();
    }

    public static void main(String[] args) {
        List<City> cities = List.of(new City("Brno", 400), new City("Praha", 1300), new City("Plzen", 180), new City("Wien", 2000));
        for (boolean strict : new boolean[] {true, false}) {
            Question question = new Question(strict);
            String found = larger(question, cities.get(0), cities.stream()).map(City::name).collect(Collectors.joining(", "));
            System.out.println(found + " after " + question.asked);
        }
        System.out.println(names(cities, true, 2).toList() + " " + names(cities, false, 0).toList());
    }
}
