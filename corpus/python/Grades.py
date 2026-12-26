"""Reads a table of grades from a file, prints a report, and writes a summary."""
import os
import statistics
import sys

DATA = """name,maths,physics,history
Alice,90,85,77
Bob,60,,81
Carol,100,95,90
Dan,45,50,x
"""


def write_sample(path):
    with open(path, "w") as f:
        f.write(DATA)


def load(path):
    students = {}
    with open(path) as f:
        header = f.readline().strip().split(",")
        subjects = header[1:]
        for number, line in enumerate(f, start=2):
            name, *grades = line.strip().split(",")
            marks = {}
            for subject, grade in zip(subjects, grades):
                if not grade:
                    continue
                try:
                    marks[subject] = int(grade)
                except ValueError:
                    print(f"line {number}: bad grade {grade!r} for {name}")
            students[name] = marks
    return subjects, students


def letter(mean):
    if mean >= 90:
        return "A"
    elif mean >= 75:
        return "B"
    elif 50 <= mean < 75:
        return "C"
    return "F"


def report(subjects, students, out=sys.stdout):
    print("Name".ljust(8) + "".join(s.rjust(10) for s in subjects) + "      mean", file=out)
    for name in sorted(students):
        marks = students[name]
        cells = [str(marks.get(s, "-")).rjust(10) for s in subjects]
        mean = statistics.mean(marks.values())
        print(f"{name:8}{''.join(cells)}{mean:10.2f} {letter(mean)}", file=out)


def best(students, subject):
    return max((m[subject], n) for n, m in students.items() if subject in m)


def main():
    path = "grades_sample.csv"
    write_sample(path)
    try:
        subjects, students = load(path)
        report(subjects, students)
        for subject in subjects:
            mark, name = best(students, subject)
            print(f"best in {subject}: {name} with {mark}")
        everything = [g for marks in students.values() for g in marks.values()]
        print("median", statistics.median(everything), "spread", round(statistics.pstdev(everything), 3))
        with open(path, "a") as f:
            print("Eve,70,71,72", file=f)
        _, students = load(path)
        print(len(students), "students,", all(students.values()))
    finally:
        os.remove(path)
    try:
        load("no-such-file.csv")
    except FileNotFoundError:
        print("no such file", file=sys.stderr)
        print("gone")


if __name__ == "__main__":
    main()
