mod Project

const name: String = "project_const_field_bounds_a_list";
const deps: List<String> = [];

record Sizes {
  myfile: Size,
}

const measured: Sizes = Sizes {
  myfile: 68,
};
