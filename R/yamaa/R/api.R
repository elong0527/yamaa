# Handwritten support for the public R API, whose exported functions, object
# constructors and S3 methods public-bindings.R generates from
# rust/interface/bindings.yaml. Every method makes one native call; behavior,
# validation and messages live in the shared Rust engine, so R and Python
# report the same results.

# An interrupt the call kept takes the path of an unhandled Ctrl+C (onintr in
# R's errors.c); stop() would end it as an error, which an error handler takes
# (#4070).
.reply <- function(reply) {
  error <- reply$error
  if (!is.null(error)) {
    if (inherits(error$condition, "interrupt")) {
      signalCondition(error$condition)
      hook <- getOption("interrupt")
      if (is.function(hook)) hook()
      cat("\n", file = stderr())
      if (is.null(getOption("interrupt"))) {
        handler <- getOption("error")
        if (is.call(handler)) eval(handler, globalenv())
        if (is.expression(handler)) for (step in handler) eval(step, globalenv())
      }
      ends <- Filter(function(restart) restart[[1L]] %in% c("browser", "tryRestart", "abort"),
        computeRestarts())
      invokeRestart(ends[[1L]])
    }
    if (!is.null(error$condition)) stop(error$condition)
    stop(.refusal(error))
  }
  reply$value
}

.refuse_argument <- function(message) {
  stop(.refusal(list(message = message,
    issues = .reply(.native_empty_issues()), paths = character(), state = FALSE)))
}

.text <- function(value, what) {
  if (!is.character(value) || length(value) != 1L || is.na(value)) {
    .refuse_argument(sprintf("`%s` must be one non-missing character string", what))
  }
  tryCatch(.utf8_raw(value), error = function(error) .refuse_argument(conditionMessage(error)))
}

.optional_text <- function(value, what) if (is.null(value)) NULL else .text(value, what)

.flag <- function(value, what) {
  if (!is.logical(value) || length(value) != 1L || is.na(value)) {
    .refuse_argument(sprintf("`%s` must be one non-missing logical value", what))
  }
  unname(value)
}

# A path argument (#4091): a leading `~` expands as base R's file functions
# expand it. Only a path expands; a name, a section or a TAR member name is
# text, which .text() takes as written.
.path <- function(value, what) {
  if (is.character(value)) value <- .expanded_paths(value)
  .text(value, what)
}

.expanded_paths <- function(value) tryCatch(path.expand(as.character(unname(value))),
  error = function(error) .refuse_argument(conditionMessage(error)))

.optional_path <- function(value, what) if (is.null(value)) NULL else .path(value, what)

.paths <- function(value, what) {
  if (!is.character(value) || length(value) == 0L || anyNA(value)) {
    .refuse_argument(sprintf("`%s` must be a non-empty character vector without missing values", what))
  }
  lapply(.expanded_paths(value), function(value) .text(value, what))
}

.texts <- function(value, what) {
  if (!is.character(value) || anyNA(value)) {
    .refuse_argument(sprintf("`%s` must be a character vector without missing values", what))
  }
  lapply(unname(value), function(value) .text(value, what))
}

.version <- function() charToRaw(as.character(getRversion()))

.capabilities <- function() {
  capabilities <- .yamaa_locked_host_capabilities()
  list(capabilities$verify, capabilities$resolve, .project_condition_details)
}

# Frames cross as a closed transport: R turns aliases and column names into
# checked UTF-8 bytes; the native module checks column text and builds Arrow.
.input_frames <- function(inputs, what) {
  if (is.null(inputs)) return(NULL)
  if (!is.list(inputs) || is.data.frame(inputs)) {
    .refuse_argument("`inputs` must be a named list of data frames")
  }
  aliases <- names(inputs)
  if (length(inputs) && (is.null(aliases) || anyNA(aliases) ||
      any(!nzchar(aliases)) || anyDuplicated(aliases))) {
    .refuse_argument("input aliases must be non-missing unique names")
  }
  lapply(seq_along(inputs), function(index) {
    frame <- inputs[[index]]
    if (!is.data.frame(frame)) .refuse_argument("each input must be a data frame")
    names <- lapply(names(frame), .text, what = "input column")
    columns <- lapply(seq_along(frame), function(column) {
      value <- frame[[column]]
      # Inspect the stored shape without dispatching on a column's class. An
      # object that cannot be unclassed still reaches native admission.
      plain <- tryCatch(unclass(value), error = function(error) value)
      if (!is.null(attr(value, "dim", exact = TRUE)) || length(plain) != nrow(frame)) {
        .refuse_argument("input columns must be vectors with one value per row")
      }
      # A character or factor column crosses whole: Rust checks each value
      # as strict UTF-8 and decodes a factor's levels once (#4883).
      list(charToRaw("native"), value)
    })
    list(.text(aliases[[index]], "input alias"), list(names, columns, as.double(nrow(frame))))
  })
}

.read_only <- function(object, name, get) makeActiveBinding(name, function() get(), object)

# A result's memo (#4071): reading a table converts all of it from Rust, so a
# table binding keeps the data frame it read. A method of the result can
# change what the handle answers (a refused save() adds its issues), so each
# method call starts the memo again. An object restored from saveRDS, an
# `.RData` file or another R process carries a copy, which is not this load's,
# so its reads reach the native handle, which refuses as expired.
.loaded <- new.env(parent = emptyenv())

.memo <- function() {
  memo <- new.env(parent = emptyenv())
  memo$loaded <- .loaded
  memo$generation <- 0L
  memo
}

# A value other than a data frame is read again on each read: a failed run's
# NULL, and a streamed run's output, a fresh stream each time.
.kept <- function(object, name, memo, get) {
  kept <- NULL
  generation <- NA_integer_
  makeActiveBinding(name, function() {
    if (!identical(memo$loaded, .loaded)) return(get())
    if (identical(generation, memo$generation)) return(kept)
    value <- get()
    if (is.data.frame(value)) {
      kept <<- value
      generation <<- memo$generation
    }
    value
  }, object)
}

.changing <- function(memo, value) {
  on.exit(memo$generation <- memo$generation + 1L)
  value
}

.object <- function(object, class) {
  lockEnvironment(object, bindings = TRUE)
  class(object) <- class
  object
}

# A progress callback (#3762), wrapped so no R error crosses Rust:
# list(0L, NULL) when it returned, list(1L, ...) for an error, which fails the
# result, and list(3L, condition) for an interrupt, which cancels the call.
.progress <- function(progress, what) {
  if (is.null(progress)) return(NULL)
  if (!is.function(progress)) {
    .refuse_argument(sprintf("`%s` must be a function or NULL", what))
  }
  force(progress)
  function(event) tryCatch({
    progress(event)
    list(0L, NULL)
  }, interrupt = function(condition) list(3L, condition),
  error = function(condition) list(1L, c(list(condition), .project_condition_details(condition))))
}
